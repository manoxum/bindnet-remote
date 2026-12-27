use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::FIRST;
use super::segment::{Ack, FIN, OPEN, Segment};
use crate::link::Link;

/// Com a janela do outro lado cheia, de quanto em quanto se pergunta se já abriu.
const PROBE: Duration = Duration::from_millis(500);

/// Um segmento a caminho e o canal que o leva.
pub struct Flight {
    pub segment: Segment,
    pub link: Arc<Link>,
    pub shared: bool,
    pub sent: Instant,
}

/// O sentido de saída de uma ligação: guarda tudo até ser confirmado.
pub struct Outgoing {
    waiting: VecDeque<Segment>,
    pub flying: BTreeMap<u64, Flight>,
    next: u64,
    acked: u64,
    limit: u64,
    open: u8,
    finished: bool,
    probed: Instant,
}

impl Outgoing {
    pub fn new(opens: bool) -> Outgoing {
        let open = if opens { OPEN } else { 0 };
        Outgoing { waiting: VecDeque::new(), flying: BTreeMap::new(), next: 0, acked: 0, limit: FIRST, open, finished: false, probed: Instant::now() }
    }

    pub fn push(&mut self, data: Vec<u8>) {
        self.append(0, data);
    }

    pub fn finish(&mut self) {
        if !std::mem::replace(&mut self.finished, true) {
            self.append(FIN, vec![]);
        }
    }

    fn append(&mut self, flags: u8, data: Vec<u8>) {
        let segment = Segment { offset: self.next, flags, data };
        self.next = segment.end();
        self.waiting.push_back(segment);
    }

    /// Bytes ainda por confirmar.
    pub fn buffered(&self) -> u64 {
        self.next - self.acked
    }

    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub fn ready(&self) -> bool {
        self.waiting.front().is_some_and(|segment| segment.data.is_empty() || segment.end() <= self.limit)
    }

    /// Moldura com o próximo segmento, de `size` bytes no máximo, que passa a estar a caminho.
    pub fn take(&mut self, id: u32, size: usize, link: &Arc<Link>, shared: bool) -> Option<Vec<u8>> {
        if !self.ready() {
            return None;
        }
        let first = self.waiting.front_mut()?;
        let segment = if first.data.len() > size { first.cut(size) } else { self.waiting.pop_front()? };
        let frame = segment.encode(id, self.open);
        self.flying.insert(segment.offset, Flight { segment, link: link.clone(), shared, sent: Instant::now() });
        Some(frame)
    }

    /// Só quando a janela está fechada e nada vai a caminho que a possa abrir.
    pub fn probe(&mut self, id: u32) -> Option<Vec<u8>> {
        let blocked = self.waits() && !self.ready() && self.flying.is_empty();
        if !blocked || self.probed.elapsed() < PROBE {
            return None;
        }
        self.probed = Instant::now();
        Some(Segment { offset: self.acked, flags: 0, data: vec![] }.encode(id, self.open))
    }

    /// Devolve o que ficou entregue, para medir o canal.
    pub fn acked(&mut self, ack: Ack) -> Vec<Flight> {
        if ack.upto > self.next {
            return vec![];
        }
        self.open = 0;
        self.limit = self.limit.max(ack.limit);
        self.acked = self.acked.max(ack.upto);
        let upto = self.acked;
        self.waiting.retain(|segment| segment.end() > upto);
        // Quem recebeu mesmo o segmento já passou dele ou ainda espera por outro antes: com os dois
        // iguais é a resposta a uma pergunta (`probe`), e o segmento desse lugar pode ir a caminho.
        let echo = Some(ack.echo).filter(|echo| *echo != ack.upto);
        let done: Vec<u64> = self.flying.iter().filter(|(at, flight)| Some(**at) == echo || flight.segment.end() <= upto).map(|(at, _)| *at).collect();
        done.iter().filter_map(|at| self.flying.remove(at)).collect()
    }

    /// O que ia por canais perdidos volta à fila, por ordem.
    pub fn lose(&mut self, lost: impl Fn(&Flight) -> bool) {
        let gone: Vec<u64> = self.flying.iter().filter(|(_, flight)| lost(flight)).map(|(at, _)| *at).collect();
        if gone.is_empty() {
            return;
        }
        self.waiting.extend(gone.iter().filter_map(|at| self.flying.remove(at)).map(|flight| flight.segment));
        self.waiting.make_contiguous().sort_by_key(|segment| segment.offset);
    }

    pub fn done(&self) -> bool {
        self.finished && self.acked == self.next
    }
}

#[cfg(test)]
mod tests {
    use super::super::WINDOW;
    use super::*;
    use crate::link::Medium;

    /// A resposta à pergunta chega depois de o segmento seguinte sair, e o canal dele cai.
    #[test]
    fn a_late_probe_answer_does_not_confirm_what_follows() {
        let link = Link::new(Medium { kind: "network", name: "a".into() }, "a".into(), "a".into(), true);
        let size = WINDOW as usize;
        let mut out = Outgoing::new(false);
        out.limit = WINDOW;
        out.push(vec![1; size]);
        out.push(vec![2; 10]);
        assert!(out.take(1, size, &link, false).is_some());
        assert_eq!(out.acked(Ack { echo: 0, upto: WINDOW, limit: WINDOW }).len(), 1);
        assert!(!out.ready());
        out.acked(Ack { echo: u64::MAX, upto: WINDOW, limit: 2 * WINDOW });
        assert!(out.take(1, size, &link, false).is_some());
        assert!(out.acked(Ack { echo: WINDOW, upto: WINDOW, limit: 2 * WINDOW }).is_empty());
        out.lose(|_| true);
        assert!(out.ready());
    }
}
