//! No controlador: o que passa pela borda vira gestos assinados.
use bindnet_uac::{Gesture, Key, Mode, Signer};

use crate::hub::Peer;
use crate::input::keys::scan;
use crate::wire::frames::{self, BUTTON, KEY, MOTION, SCROLL, UAC_GESTURE};

/// Os gestos assinados para um nó, com as frações de píxel por andar.
pub struct Steering {
    pub(super) signer: Signer,
    rest: (f32, f32),
    /// Está lá agora. Ao voltar a entrar, o mesmo desafio continua a contagem.
    pub(super) open: bool,
}

impl Steering {
    pub(super) fn new(signer: Signer) -> Self {
        Self { signer, rest: (0.0, 0.0), open: true }
    }

    /// O gesto que corresponde a esta mensagem; a um UAC as letras e as outras teclas não vão.
    fn gesture(&mut self, kind: u8, data: &[u8]) -> Option<Gesture> {
        let small = |value: i32| value.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        match kind {
            MOTION => frames::read_motion(data).map(|(x, y)| {
                let (x, y) = (x + self.rest.0, y + self.rest.1);
                self.rest = (x.fract(), y.fract());
                Gesture::Move(small(x as i32), small(y as i32))
            }),
            SCROLL => frames::read_scroll(data).map(|(x, y)| Gesture::Wheel(small(x), small(y))),
            BUTTON => frames::read_code(data).and_then(|(code, down)| match code {
                272..=274 => Some(Gesture::Button((code - 272) as u8, down)),
                _ => None,
            }),
            KEY => frames::read_code(data).and_then(|(code, down)| match (self.signer.mode(), code) {
                (Mode::Window | Mode::Lock, _) => scan(code).map(|(code, extended)| Gesture::Scan(code, extended, down)),
                (Mode::Prompt, 28 | 96) => Some(Gesture::Key(Key::Enter, down)),
                (Mode::Prompt, 1) => Some(Gesture::Key(Key::Escape, down)),
                (Mode::Prompt, 15) => Some(Gesture::Key(Key::Tab, down)),
                _ => None,
            }),
            _ => None,
        }
    }
}

impl Peer {
    /// Um gesto que passou pela borda: com um UAC, o bloqueio ou uma janela de administrador lá, vai
    /// assinado ou não vai.
    pub fn steer(&mut self, kind: u8, data: Vec<u8>) {
        let Some(steering) = self.uac.as_mut().filter(|steering| steering.open) else { return self.drive(kind, data) };
        if let Some(gesture) = steering.gesture(kind, &data) {
            let message = steering.signer.sign(gesture);
            self.links.send(UAC_GESTURE, message);
        }
    }

    /// Entra-se de novo: se ainda houver um UAC ou uma janela aberta, o nó volta a dizê-lo.
    pub(in crate::hub) fn pause_signing(&mut self) {
        if let Some(steering) = self.uac.as_mut() {
            steering.open = false;
        }
    }

    /// Várias vezes por segundo: sem isto, o ajudante larga o que está premido.
    pub(in crate::hub) fn confirm_signed(&mut self) {
        if let Some(message) = self.uac.as_mut().filter(|steering| steering.open).and_then(|steering| steering.signer.hold()) {
            self.links.send(UAC_GESTURE, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steering(mark: u8) -> Steering {
        let identity = bindnet_uac::Identity::generate().unwrap().0;
        let challenge: Vec<u8> = [mark].into_iter().chain([0; 16]).collect();
        Steering::new(Signer::answer(identity, &challenge).unwrap())
    }

    #[test]
    fn only_the_mouse_and_three_keys_reach_a_uac() {
        let mut uac = steering(1);
        assert_eq!(uac.gesture(MOTION, &frames::motion(3.4, -2.0)), Some(Gesture::Move(3, -2)));
        assert_eq!(uac.gesture(BUTTON, &frames::code(273, true)), Some(Gesture::Button(1, true)));
        assert_eq!(uac.gesture(KEY, &frames::code(1, false)), Some(Gesture::Key(Key::Escape, false)));
        assert_eq!(uac.gesture(KEY, &frames::code(30, true)), None);
        assert_eq!(uac.gesture(BUTTON, &frames::code(275, true)), None);
    }

    #[test]
    fn an_admin_window_gets_the_keyboard_and_slow_moves() {
        let mut window = steering(3);
        assert_eq!(window.gesture(KEY, &frames::code(30, true)), Some(Gesture::Scan(30, false, true)));
        assert_eq!(window.gesture(KEY, &frames::code(103, true)), Some(Gesture::Scan(0x48, true, true)), "seta para cima");
        let moved: i32 = (0..10).map(|_| if let Some(Gesture::Move(x, _)) = window.gesture(MOTION, &frames::motion(0.5, 0.0)) { x.into() } else { 0 }).sum();
        assert_eq!(moved, 5, "meio píxel de cada vez não se perde");
    }

    #[test]
    fn the_lock_screen_gets_the_keyboard_to_type_the_pin() {
        let mut lock = steering(4);
        assert_eq!(lock.gesture(KEY, &frames::code(2, true)), Some(Gesture::Scan(2, false, true)));
        assert_eq!(lock.gesture(KEY, &frames::code(28, true)), Some(Gesture::Scan(28, false, true)));
    }
}
