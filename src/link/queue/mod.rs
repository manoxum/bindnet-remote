use std::collections::VecDeque;
use std::sync::Mutex;

use tokio::sync::Notify;

use crate::wire::frames::{self, AUDIO, CURSORS, MOTION, POINTER, SPEAKER, VIDEO};

mod apart;
#[cfg(test)]
mod tests;
mod trail;

use trail::Trail;
pub use trail::{Left, is_gesture};

/// Cem milissegundos de som.
const MAX_SOUND: usize = 20;

pub type Frame = (u8, Vec<u8>);

/// O que espera para sair: primeiro o controle, depois o som, um UAC que se está a ver, a imagem e por fim ficheiros.
/// Movimentos por enviar juntam-se num só, por isso um canal ocupado nunca acumula atraso.
#[derive(Default)]
pub struct Queue {
    waiting: Mutex<Waiting>,
    ready: Notify,
    /// Há imagem ou ficheiros: num canal por UDP saem à parte dos gestos.
    loaded: Notify,
    /// Deixou de haver imagens à espera.
    space: Notify,
}

#[derive(Default)]
struct Waiting {
    control: VecDeque<Frame>,
    /// Pequeno e regular: atrás de uma imagem grande ouvia-se aos soluços.
    sound: VecDeque<Frame>,
    /// A visão de um UAC: nada se salta nem se troca, e cede a vez aos gestos.
    view: VecDeque<Frame>,
    media: VecDeque<Frame>,
    media_bytes: usize,
    bulk: VecDeque<Frame>,
    trail: Trail,
    /// O último da fila já tem número do outro lado: não se lhe junta mais nada.
    counted: bool,
}

pub fn is_whole(frame: &Frame) -> bool {
    frame.0 == VIDEO && frame.1.first() == Some(&1)
}

impl Waiting {
    /// Deita fora as imagens anteriores à última completa.
    fn skip(&mut self) {
        let last = self.media.iter().rposition(is_whole).unwrap_or(0);
        self.media_bytes -= self.media.drain(..last).map(|frame| frame.1.len()).sum::<usize>();
    }

    fn take_control(&mut self) -> Option<Frame> {
        let frame = self.control.pop_front()?;
        self.trail.leaves(&frame);
        Some(frame)
    }
}

impl Queue {
    pub fn control(&self, kind: u8, data: Vec<u8>) {
        let mut waiting = self.waiting.lock().unwrap();
        let counted = std::mem::take(&mut waiting.counted);
        match waiting.control.back_mut().filter(|_| !counted) {
            Some((MOTION, last)) if kind == MOTION => {
                if let (Some((ax, ay)), Some((bx, by))) = (frames::read_motion(last), frames::read_motion(&data)) {
                    *last = frames::motion(ax + bx, ay + by);
                }
            }
            Some((last_kind @ (POINTER | CURSORS), last)) if kind == *last_kind => *last = data,
            _ => waiting.control.push_back((kind, data)),
        }
        self.ready.notify_one();
    }

    /// Recusa quando já há mais de `limit` bytes à espera; uma moldura sozinha passa sempre.
    pub fn media(&self, kind: u8, data: Vec<u8>, limit: usize) -> bool {
        let mut waiting = self.waiting.lock().unwrap();
        if kind == AUDIO || kind == SPEAKER {
            // Sem escoar, o som antigo já não interessa.
            if waiting.sound.len() >= MAX_SOUND {
                waiting.sound.pop_front();
            }
            waiting.sound.push_back((kind, data));
            self.ready.notify_one();
            return true;
        }
        if waiting.media_bytes > 0 && waiting.media_bytes + data.len() > limit {
            return false;
        }
        waiting.media_bytes += data.len();
        waiting.media.push_back((kind, data));
        self.ready.notify_one();
        self.loaded.notify_one();
        true
    }

    fn has_media(&self) -> bool {
        self.waiting.lock().unwrap().media_bytes > 0
    }

    /// Espera até não haver nenhuma imagem à espera (pode haver uma a sair).
    pub async fn room(&self) {
        loop {
            let space = self.space.notified();
            if !self.has_media() {
                return;
            }
            space.await;
        }
    }

    pub fn bulk(&self, kind: u8, data: Vec<u8>) {
        self.waiting.lock().unwrap().bulk.push_back((kind, data));
        self.ready.notify_one();
        self.loaded.notify_one();
    }

    fn take(&self) -> Option<Frame> {
        self.waiting.lock().unwrap().trail.whole();
        self.take_urgent(false).or_else(|| self.take_heavy())
    }

    fn take_heavy(&self) -> Option<Frame> {
        let mut waiting = self.waiting.lock().unwrap();
        if let Some(frame) = waiting.media.pop_front() {
            waiting.media_bytes -= frame.1.len();
            if waiting.media_bytes == 0 {
                self.space.notify_waiters();
            }
            return Some(frame);
        }
        waiting.bulk.pop_front()
    }

    pub async fn next(&self) -> Frame {
        loop {
            if let Some(frame) = self.take() {
                return frame;
            }
            self.ready.notified().await;
        }
    }
}
