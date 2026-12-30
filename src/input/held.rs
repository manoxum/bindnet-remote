use std::collections::BTreeSet;

use super::{Act, keys};
use crate::wire::frames::{self, BUTTON, ENTER, HELD, KEY, LEAVE, MOTION, POINTER, SCROLL, TEXT};

/// Primeiro código evdev de botão de rato; abaixo são teclas.
const FIRST_BUTTON: u16 = 0x100;

/// Traduz as molduras de quem controla e lembra o que ficou premido, para nada ficar preso.
#[derive(Default)]
pub struct Held(BTreeSet<u16>);

/// Do 0x160 em diante voltam a ser teclas.
pub fn is_button(code: u16) -> bool {
    (FIRST_BUTTON..0x160).contains(&code)
}

fn press(code: u16, down: bool) -> Act {
    if is_button(code) { Act::Button(code, down) } else { Act::Key(code, down) }
}

impl Held {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, any: &[u16]) -> bool {
        any.iter().any(|code| self.0.contains(code))
    }

    pub fn buttons(&self) -> bool {
        self.0.range(FIRST_BUTTON..0x160).next().is_some()
    }

    pub fn set(&mut self, code: u16, down: bool) {
        if down {
            self.0.insert(code)
        } else {
            self.0.remove(&code)
        };
    }

    /// Os largares que um HELD traz consigo (o que está premido e ele já não diz), para quando ele
    /// próprio não se pode aplicar.
    pub fn let_up(&self, wanted: &[u16]) -> Vec<(u8, Vec<u8>)> {
        let gone = self.0.iter().filter(|code| !wanted.contains(code));
        gone.map(|&code| (if matches!(press(code, false), Act::Button(..)) { BUTTON } else { KEY }, frames::code(code, false))).collect()
    }

    pub fn read(&mut self, kind: u8, data: &[u8]) -> Vec<Act> {
        let one = match kind {
            ENTER => frames::read_enter(data).map(|(side, at, screen)| {
                let at = f64::from(at) / 65535.0;
                screen.map_or(Act::Enter(side, at), |index| Act::EnterScreen(index, side, at))
            }),
            MOTION => frames::read_motion(data).map(|(dx, dy)| Act::Motion(dx, dy)),
            POINTER => frames::read_pointer(data).map(|(x, y)| Act::Point(f64::from(x) / 65535.0, f64::from(y) / 65535.0)),
            SCROLL => frames::read_scroll(data).map(|(dx, dy)| Act::Scroll(dx.clamp(-12000, 12000), dy.clamp(-12000, 12000))),
            TEXT => String::from_utf8(data.to_vec()).ok().map(Act::Text),
            KEY | BUTTON => frames::read_code(data).map(|(code, down)| {
                self.set(code, down);
                press(code, down)
            }),
            HELD => return self.confirm(frames::read_codes(data).into_iter().collect()),
            LEAVE => return self.release(),
            _ => None,
        };
        one.into_iter().collect()
    }

    /// Um HELD larga o que já não diz, mas só volta a premir o que não se repete: um estado velho
    /// de quem controla deixava uma tecla a repetir-se sem parar.
    fn confirm(&mut self, mut wanted: BTreeSet<u16>) -> Vec<Act> {
        wanted.retain(|&code| self.0.contains(&code) || !keys::repeats(code));
        self.become_(wanted)
    }

    fn become_(&mut self, wanted: BTreeSet<u16>) -> Vec<Act> {
        let gone = self.0.difference(&wanted).map(|&code| press(code, false));
        let acts = gone.chain(wanted.difference(&self.0).map(|&code| press(code, true))).collect();
        self.0 = wanted;
        acts
    }

    /// Larga tudo.
    pub fn release(&mut self) -> Vec<Act> {
        self.become_(BTreeSet::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stays_pressed() {
        let mut held = Held::default();
        assert_eq!(held.read(KEY, &frames::code(29, true)), [Act::Key(29, true)]);
        assert_eq!(held.read(BUTTON, &frames::code(272, true)), [Act::Button(272, true)]);
        assert!(held.buttons());
        // Mudança de canal: o Ctrl foi largado e o Shift premido entretanto.
        assert_eq!(held.read(HELD, &frames::codes([42, 272])), [Act::Key(29, false), Act::Key(42, true)]);
        assert_eq!(held.read(LEAVE, &[]), [Act::Key(42, false), Act::Button(272, false)]);
        assert!(held.is_empty());
    }

    #[test]
    fn a_refused_list_still_releases() {
        let mut held = Held::default();
        for (kind, code) in [(KEY, 30), (KEY, 46), (BUTTON, 272)] {
            held.read(kind, &frames::code(code, true));
        }
        assert_eq!(held.let_up(&[46]), [(KEY, frames::code(30, false)), (BUTTON, frames::code(272, false))]);
        assert!(held.let_up(&[30, 46, 272, 1]).is_empty());
    }

    #[test]
    fn a_list_never_presses_a_key_that_repeats() {
        let mut held = Held::default();
        // O C já largado aqui que quem controla ainda julga premido: não volta.
        assert!(held.read(HELD, &frames::codes([46])).is_empty());
        assert!(held.is_empty());
        // Modificadores e botões voltam; o C que continua premido fica.
        assert_eq!(held.read(HELD, &frames::codes([42, 46, 272])), [Act::Key(42, true), Act::Button(272, true)]);
        assert_eq!(held.read(KEY, &frames::code(46, true)), [Act::Key(46, true)]);
        assert!(held.read(HELD, &frames::codes([42, 46, 272])).is_empty());
    }
}
