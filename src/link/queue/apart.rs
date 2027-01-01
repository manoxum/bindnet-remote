//! A fila de um canal por UDP: os gestos e a imagem saem cada um pelo seu lado.
use super::{Frame, Queue, is_whole};
use crate::wire::frames::{HELD, KEY, MOTION, PING, POINTER, PONG, SCROLL, VIEW_INFO, read_code};

const CTRL: [u16; 4] = [29, 97, 125, 126];
const INSERT: u16 = 110;

/// Este gesto pode ser o que cola: uma tecla com Ctrl ou Meta, Insert, um clique, ou o que não se conhece.
fn may_paste((kind, data): &Frame, ctrl: bool) -> bool {
    match *kind {
        MOTION | POINTER | SCROLL | HELD | PING | PONG => false,
        KEY => ctrl || read_code(data).is_none_or(|(code, _)| code == INSERT),
        _ => true,
    }
}

pub fn is_ctrl(code: u16) -> bool {
    CTRL.contains(&code)
}

impl Queue {
    /// Um pedaço do UAC que o outro lado está a ver.
    pub fn view(&self, kind: u8, data: Vec<u8>) {
        self.waiting.lock().unwrap().view.push_back((kind, data));
        self.ready.notify_one();
    }

    /// O próximo gesto ou som. Com `full` não cabem mais gestos agora: ficam aqui a juntar-se.
    pub async fn urgent(&self, full: bool) -> Frame {
        self.waiting.lock().unwrap().trail.whole();
        loop {
            if let Some(frame) = self.take_urgent(full) {
                return frame;
            }
            self.ready.notified().await;
        }
    }

    /// O que passa entre dois pedaços de uma moldura grande: só o que é pequeno, e nunca o anúncio de
    /// uma imagem nova, que não pode chegar antes do fim da anterior. A ordem mantém-se: o que não
    /// passa segura o que vem atrás, exceto o som. Atrás de um texto copiado (`text`) também fica
    /// tudo o que o possa colar.
    pub fn between(&self, size: usize, text: bool) -> Option<Frame> {
        let mut waiting = self.waiting.lock().unwrap();
        let ctrl = waiting.trail.ctrl();
        let next = waiting.control.front().is_some_and(|frame| frame.1.len() <= size && frame.0 != VIEW_INFO && !(text && may_paste(frame, ctrl)));
        let gesture = if next { waiting.take_control() } else { None };
        gesture.or_else(|| waiting.sound.pop_front())
    }

    pub(super) fn take_urgent(&self, full: bool) -> Option<Frame> {
        let mut waiting = self.waiting.lock().unwrap();
        let gesture = if full { None } else { waiting.take_control() };
        gesture.or_else(|| waiting.sound.pop_front()).or_else(|| if full { None } else { waiting.view.pop_front() })
    }

    /// A próxima imagem ou, sem nenhuma, o próximo bloco. Havendo uma completa à espera, as
    /// anteriores já não fazem falta.
    pub async fn heavy(&self) -> Frame {
        loop {
            self.waiting.lock().unwrap().skip();
            if let Some(frame) = self.take_heavy() {
                return frame;
            }
            self.loaded.notified().await;
        }
    }

    /// Espera até haver uma imagem completa na fila: a que está a sair já não interessa.
    pub async fn superseded(&self) {
        while !self.waiting.lock().unwrap().media.iter().any(is_whole) {
            self.loaded.notified().await;
        }
    }
}
