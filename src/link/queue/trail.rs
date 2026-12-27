//! O que já saiu por um canal e ainda não se sabe se chegou: ao trocar de canal, é o que se repete.
//! Os gestos contam-se pela ordem em que saem; o número não vai em cada um, só no anúncio da troca.
use std::collections::VecDeque;

use super::apart::is_ctrl;
use super::{Frame, Queue};
use crate::wire::frames::{BUTTON, CLIPBOARD, ENTER, HELD, KEY, LEAVE, MOTION, PING, POINTER, RESUME, SCROLL, TEXT, read_code, read_codes, read_resume};

pub fn is_gesture(kind: u8) -> bool {
    matches!(kind, KEY | BUTTON | MOTION | POINTER | SCROLL | ENTER | LEAVE | TEXT)
}

struct Mark {
    ping: Vec<u8>,
    /// Quantos gestos já tinham saído antes desta medida, e se o texto copiado também.
    next: u64,
    text: bool,
}

#[derive(Default)]
pub struct Trail {
    /// Número do próximo gesto a sair.
    next: u64,
    sent: VecDeque<Frame>,
    marks: VecDeque<Mark>,
    /// O texto copiado que saiu por último, e se já saiu todo.
    text: Option<(Vec<u8>, bool)>,
    ctrl: bool,
}

/// O que um canal deixa por confirmar ou por enviar.
#[derive(Default)]
pub struct Left {
    /// Número do primeiro gesto de `frames`.
    pub first: u64,
    pub text: Option<Vec<u8>>,
    pub frames: Vec<Frame>,
    /// Quantos dos primeiros já tinham saído: podem ter chegado.
    pub sent: usize,
}

impl Left {
    /// Deixa cair os primeiros; os números dos outros não mudam.
    pub fn skip(&mut self, count: usize) {
        self.first += self.frames.drain(..count).filter(|(kind, _)| is_gesture(*kind)).count() as u64;
        self.sent = self.sent.saturating_sub(count);
    }
}

impl Trail {
    /// Esta moldura vai agora para o canal.
    pub fn leaves(&mut self, (kind, data): &Frame) {
        match *kind {
            RESUME => {
                let next = read_resume(data).map_or(0, |resume| resume.first);
                *self = Trail { next, ..Trail::default() };
            }
            PING => self.marks.push_back(Mark { ping: data.clone(), next: self.next, text: self.text.as_ref().is_some_and(|text| text.1) }),
            CLIPBOARD => self.text = Some((data.clone(), false)),
            HELD => self.ctrl = read_codes(data).into_iter().any(is_ctrl),
            kind if is_gesture(kind) => {
                if let Some((_, down)) = read_code(data).filter(|(code, _)| kind == KEY && is_ctrl(*code)) {
                    self.ctrl = down;
                }
                self.sent.push_back((kind, data.clone()));
                self.next += 1;
            }
            _ => {}
        }
    }

    /// Uma tecla Ctrl ou Meta vai premida: a seguinte pode colar.
    pub fn ctrl(&self) -> bool {
        self.ctrl
    }

    /// O que saiu antes já saiu por inteiro.
    pub fn whole(&mut self) {
        if let Some(text) = &mut self.text {
            text.1 = true;
        }
    }

    /// Voltou a resposta a esta medida: tudo o que saiu antes dela chegou.
    fn confirm(&mut self, ping: &[u8]) {
        let Some(at) = self.marks.iter().position(|mark| mark.ping == ping) else { return };
        let Some(mark) = self.marks.drain(..=at).next_back() else { return };
        let missing = (self.next - mark.next) as usize;
        self.sent.drain(..self.sent.len().saturating_sub(missing));
        if mark.text {
            self.text = None;
        }
    }
}

impl Queue {
    pub fn confirm(&self, ping: &[u8]) {
        self.waiting.lock().unwrap().trail.confirm(ping);
    }

    /// O controle vai para outro canal: leva o que este não confirmou e o que nem chegou a sair.
    pub fn leave(&self) -> Left {
        let mut waiting = self.waiting.lock().unwrap();
        let trail = std::mem::take(&mut waiting.trail);
        let mut left = Left { first: trail.next - trail.sent.len() as u64, text: trail.text.map(|text| text.0), ..Left::default() };
        left.frames.extend(trail.sent);
        left.sent = left.frames.len();
        for frame in std::mem::take(&mut waiting.control) {
            match frame.0 {
                // Nem chegou a começar aqui.
                RESUME => left.first = read_resume(&frame.1).map_or(0, |resume| resume.first),
                CLIPBOARD => left.frames.push(frame),
                kind if is_gesture(kind) => left.frames.push(frame),
                _ => waiting.control.push_back(frame),
            }
        }
        left
    }

    /// O controle passa a ir por aqui, a começar pelo que ficou para trás. Nada disso se junta: do
    /// outro lado conta-se um a um.
    pub fn resume(&self, start: Vec<u8>, left: Left) {
        let mut waiting = self.waiting.lock().unwrap();
        waiting.control.push_back((RESUME, start));
        waiting.control.extend(left.text.map(|text| (CLIPBOARD, text)));
        waiting.control.extend(left.frames);
        waiting.counted = true;
        self.ready.notify_one();
    }
}
