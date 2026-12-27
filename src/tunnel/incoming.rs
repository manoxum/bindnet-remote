use std::collections::BTreeMap;

use super::WINDOW;
use super::segment::{Ack, FIN, Segment};

/// O sentido de entrada: canais diferentes trocam a ordem, e o que se repete chega duas vezes.
#[derive(Default)]
pub struct Incoming {
    expected: u64,
    parts: BTreeMap<u64, Segment>,
    read: u64,
    told: u64,
    pub finished: bool,
}

impl Incoming {
    /// O que ficou pronto a entregar; `None` se não coube na janela (nem se confirma).
    pub fn accept(&mut self, segment: Segment) -> Option<Vec<Vec<u8>>> {
        if segment.end() > self.read + WINDOW + 1 {
            return None;
        }
        let known = self.parts.get(&segment.offset).is_some_and(|part| part.end() >= segment.end());
        if segment.end() > self.expected && !known {
            self.parts.insert(segment.offset, segment);
        }
        let mut ready = vec![];
        while let Some(entry) = self.parts.first_entry().filter(|entry| *entry.key() <= self.expected) {
            let mut part = entry.remove();
            if part.end() <= self.expected {
                continue;
            }
            self.finished |= part.flags & FIN != 0;
            let fresh = part.data.split_off((self.expected - part.offset) as usize);
            self.expected = part.offset + part.data.len() as u64 + fresh.len() as u64 + u64::from(part.flags & FIN != 0);
            if !fresh.is_empty() {
                ready.push(fresh);
            }
        }
        Some(ready)
    }

    /// A aplicação leu `size` bytes; `true` quando vale a pena anunciar a janela nova.
    pub fn consume(&mut self, size: usize) -> bool {
        self.read += size as u64;
        self.read + WINDOW - self.told >= WINDOW / 4
    }

    pub fn ack(&mut self, echo: u64) -> Ack {
        self.told = self.read + WINDOW;
        Ack { echo, upto: self.expected, limit: self.told }
    }
}
