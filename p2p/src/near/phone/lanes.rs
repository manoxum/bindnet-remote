use std::collections::VecDeque;
use std::future::pending;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::Notify;

use crate::home::User;
use crate::near::{AUDIO, Frame, SPEAKER, Side, VIDEO, is_whole};

/// Gestos à espera; com mais, o app junta os movimentos do lado dele.
const GESTURES: usize = 8;
/// Cinquenta milissegundos de som: mais velho já não interessa.
const SOUNDS: usize = 10;
/// O que chegou e o app não leu. Com mais, ele parou: acaba o canal e fica o TCP.
const UNREAD: usize = 16 << 20;

/// Molduras entre os fios do app, que esperam parados, e o da rede.
pub struct Lanes {
    patience: Duration,
    leaving: Mutex<Leaving>,
    arriving: Mutex<Arriving>,
    /// Há lugar para enviar mais.
    room: Condvar,
    /// Há o que ler.
    news: Condvar,
    ready: Notify,
    loaded: Notify,
    closing: Notify,
}

#[derive(Default)]
struct Leaving {
    gestures: VecDeque<Frame>,
    sounds: VecDeque<Frame>,
    heavy: VecDeque<Frame>,
    ended: bool,
}

#[derive(Default)]
struct Arriving {
    frames: VecDeque<Frame>,
    bytes: usize,
    ended: bool,
}

impl Lanes {
    pub fn new(patience: Duration) -> Lanes {
        Lanes {
            patience,
            leaving: Mutex::default(),
            arriving: Mutex::default(),
            room: Condvar::new(),
            news: Condvar::new(),
            ready: Notify::new(),
            loaded: Notify::new(),
            closing: Notify::new(),
        }
    }

    /// Entrega uma moldura; espera parado se a rede não acompanha. `heavy`: imagem ou serviços, que
    /// saem à parte. `false` = o canal acabou.
    pub fn send(&self, frame: Frame, heavy: bool) -> bool {
        let mut leaving = self.leaving.lock().unwrap();
        if heavy {
            // Uma imagem completa dispensa as que ainda não saíram.
            if is_whole(&frame) {
                leaving.heavy.retain(|frame| frame.0 != VIDEO);
            }
            leaving = self.wait(leaving, |leaving| !leaving.heavy.is_empty());
            leaving.heavy.push_back(frame);
            self.loaded.notify_one();
        } else {
            if frame.0 == AUDIO || frame.0 == SPEAKER {
                if leaving.sounds.len() >= SOUNDS {
                    leaving.sounds.pop_front();
                }
                leaving.sounds.push_back(frame);
            } else {
                leaving = self.wait(leaving, |leaving| leaving.gestures.len() >= GESTURES);
                leaving.gestures.push_back(frame);
            }
            self.ready.notify_one();
        }
        !leaving.ended
    }

    fn wait<'a>(&self, leaving: MutexGuard<'a, Leaving>, full: impl Fn(&Leaving) -> bool) -> MutexGuard<'a, Leaving> {
        self.room.wait_while(leaving, |leaving| !leaving.ended && full(leaving)).unwrap()
    }

    /// Espera parado pela próxima moldura; `None` = acabou.
    pub fn receive(&self) -> Option<Frame> {
        let waiting = |arriving: &mut Arriving| arriving.frames.is_empty() && !arriving.ended;
        let mut arriving = self.news.wait_while(self.arriving.lock().unwrap(), waiting).unwrap();
        let frame = arriving.frames.pop_front()?;
        arriving.bytes -= frame.1.len();
        Some(frame)
    }

    pub fn close(&self) {
        self.ended();
        self.closing.notify_one();
    }
}

impl User for Lanes {
    fn stranded(&self) {
        self.ended();
    }
}

impl Side for Lanes {
    async fn urgent(&self, full: bool) -> Frame {
        loop {
            let found = {
                let mut leaving = self.leaving.lock().unwrap();
                let gesture = if full { None } else { leaving.gestures.pop_front() };
                gesture.or_else(|| leaving.sounds.pop_front())
            };
            if let Some(frame) = found {
                self.room.notify_all();
                return frame;
            }
            self.ready.notified().await;
        }
    }

    async fn heavy(&self) -> Frame {
        loop {
            let found = self.leaving.lock().unwrap().heavy.pop_front();
            if let Some(frame) = found {
                self.room.notify_all();
                return frame;
            }
            self.loaded.notified().await;
        }
    }

    async fn superseded(&self) {
        while !self.leaving.lock().unwrap().heavy.iter().any(is_whole) {
            self.loaded.notified().await;
        }
    }

    fn carried(&self, _: u8, _: &[u8]) {}

    fn moved(&self, _: usize) {}

    fn arrived(&self, kind: u8, data: Vec<u8>, _: &mut impl FnMut(u8, Vec<u8>)) {
        let mut arriving = self.arriving.lock().unwrap();
        arriving.bytes += data.len();
        arriving.frames.push_back((kind, data));
        let stuck = arriving.bytes > UNREAD;
        drop(arriving);
        self.news.notify_one();
        if stuck {
            self.close();
        }
    }

    fn patience(&self) -> Duration {
        self.patience
    }

    async fn closing(&self) {
        self.closing.notified().await;
    }

    /// Quem mede é o app, com as mesmas molduras de sempre.
    async fn ping(&self) {
        pending().await
    }

    fn ended(&self) {
        self.leaving.lock().unwrap().ended = true;
        self.arriving.lock().unwrap().ended = true;
        self.room.notify_all();
        self.news.notify_all();
    }
}
