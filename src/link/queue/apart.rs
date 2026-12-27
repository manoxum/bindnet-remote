//! A fila de um canal por UDP: os gestos e a imagem saem cada um pelo seu lado.
use super::{Frame, Queue, is_whole};

impl Queue {
    /// O próximo gesto ou som. Com `full` não cabem mais gestos agora: ficam aqui a juntar-se.
    pub async fn urgent(&self, full: bool) -> Frame {
        loop {
            if let Some(frame) = self.take_urgent(full) {
                return frame;
            }
            self.ready.notified().await;
        }
    }

    /// Um gesto ou som que já esteja à espera.
    pub fn urgent_now(&self) -> Option<Frame> {
        self.take_urgent(false)
    }

    pub(super) fn take_urgent(&self, full: bool) -> Option<Frame> {
        let mut waiting = self.waiting.lock().unwrap();
        let gesture = if full { None } else { waiting.control.pop_front() };
        gesture.or_else(|| waiting.sound.pop_front())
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
