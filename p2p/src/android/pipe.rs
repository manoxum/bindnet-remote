use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};

use tokio::sync::Notify;

/// Bytes entre o fio da rede e um fio que espera parado. Acabado, ninguém fica preso nele.
pub struct Pipe {
    limit: usize,
    inside: Mutex<Inside>,
    /// Para quem espera parado, e para quem espera no fio da rede.
    changed: Condvar,
    news: Notify,
}

#[derive(Default)]
struct Inside {
    bytes: VecDeque<u8>,
    ended: bool,
}

impl Pipe {
    pub fn new(limit: usize) -> Pipe {
        Pipe { limit, inside: Mutex::default(), changed: Condvar::new(), news: Notify::new() }
    }

    /// Não entra mais nada; o que cá está ainda se lê.
    pub fn end(&self) {
        self.inside.lock().unwrap().ended = true;
        self.changed.notify_all();
        self.news.notify_one();
    }

    fn take(&self, mut inside: MutexGuard<Inside>, most: usize) -> Vec<u8> {
        let size = most.min(inside.bytes.len());
        let taken = inside.bytes.drain(..size).collect();
        drop(inside);
        self.changed.notify_all();
        self.news.notify_one();
        taken
    }

    /// Espera parado pelo que houver; vazio = acabou.
    pub fn read(&self, most: usize) -> Vec<u8> {
        let inside = self.changed.wait_while(self.inside.lock().unwrap(), |inside| inside.bytes.is_empty() && !inside.ended).unwrap();
        self.take(inside, most)
    }

    /// Espera parado por lugar; `false` = acabou.
    pub fn write(&self, data: &[u8]) -> bool {
        let mut inside = self.changed.wait_while(self.inside.lock().unwrap(), |inside| inside.full(self.limit)).unwrap();
        if inside.ended {
            return false;
        }
        inside.bytes.extend(data);
        drop(inside);
        self.news.notify_one();
        true
    }

    /// O mesmo, no fio da rede, sem parar.
    pub async fn pull(&self, most: usize) -> Vec<u8> {
        let ready = || {
            let inside = self.inside.lock().unwrap();
            (!inside.bytes.is_empty() || inside.ended).then(|| self.take(inside, most))
        };
        loop {
            if let Some(data) = ready() {
                return data;
            }
            self.news.notified().await;
        }
    }

    pub async fn push(&self, data: &[u8]) -> bool {
        while self.inside.lock().unwrap().full(self.limit) {
            self.news.notified().await;
        }
        let mut inside = self.inside.lock().unwrap();
        if !inside.ended {
            inside.bytes.extend(data);
        }
        let open = !inside.ended;
        drop(inside);
        self.changed.notify_all();
        open
    }
}

impl Inside {
    fn full(&self, limit: usize) -> bool {
        self.bytes.len() >= limit && !self.ended
    }
}
