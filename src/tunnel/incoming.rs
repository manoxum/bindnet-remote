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
    /// Memória dos segmentos guardados: sobrepostos, não podem crescer sem limite.
    held: u64,
    pub finished: bool,
}

/// O que um segmento guardado ocupa, contando com ele próprio.
fn cost(segment: &Segment) -> u64 {
    segment.data.len() as u64 + 64
}

impl Incoming {
    /// O que ficou pronto a entregar; `None` se não coube na janela (nem se confirma).
    pub fn accept(&mut self, segment: Segment) -> Option<Vec<Vec<u8>>> {
        if segment.end() > self.read + WINDOW + 1 {
            return None;
        }
        let known = self.parts.get(&segment.offset).is_some_and(|part| part.end() >= segment.end());
        if segment.end() > self.expected && !known {
            let size = cost(&segment);
            // O que falta para avançar entra sempre: recusá-lo parava a ligação de vez.
            if segment.offset > self.expected && self.held + size > 2 * WINDOW {
                return None;
            }
            self.held += size;
            if let Some(old) = self.parts.insert(segment.offset, segment) {
                self.held -= cost(&old);
            }
        }
        let mut ready = vec![];
        while let Some(entry) = self.parts.first_entry().filter(|entry| *entry.key() <= self.expected) {
            let mut part = entry.remove();
            self.held -= cost(&part);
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
    pub fn consume(&mut self, size: usize, window: u64) -> bool {
        self.read += size as u64;
        self.read + window >= self.told + window / 4
    }

    /// Uma janela já anunciada não encolhe.
    pub fn ack(&mut self, echo: u64, window: u64) -> Ack {
        self.told = self.told.max(self.read + window);
        Ack { echo, upto: self.expected, limit: self.told }
    }

    pub fn upto(&self) -> u64 {
        self.expected
    }

    /// Memória ocupada: o que a aplicação ainda não leu e o que chegou fora de ordem.
    pub fn holding(&self) -> u64 {
        self.expected.saturating_sub(self.read) + self.held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_segments_do_not_grow_forever() {
        let mut incoming = Incoming::default();
        for offset in 1..200 {
            incoming.accept(Segment { offset, flags: 0, data: vec![7; 1 << 20] });
        }
        assert!(incoming.held <= 2 * WINDOW && incoming.parts.len() < 5);

        // Muitos pedaços vazios também ocupam memória.
        let mut incoming = Incoming::default();
        for offset in 1..100_000 {
            incoming.accept(Segment { offset, flags: FIN, data: vec![] });
        }
        assert!(incoming.held <= 2 * WINDOW);

        // Mesmo cheio, avança com o que faltava.
        assert!(incoming.accept(Segment { offset: 0, flags: 0, data: vec![1; 8] }).is_some_and(|ready| !ready.is_empty()));

        // Uma janela inteira ao contrário cabe, e no fim nada fica guardado.
        let mut incoming = Incoming::default();
        let size = 16 << 10;
        let pieces = WINDOW / size;
        let ready: usize = (0..pieces)
            .rev()
            .map(|piece| incoming.accept(Segment { offset: piece * size, flags: 0, data: vec![1; size as usize] }).unwrap().iter().map(Vec::len).sum::<usize>())
            .sum();
        assert_eq!((ready as u64, incoming.held), (WINDOW, 0));
    }
}
