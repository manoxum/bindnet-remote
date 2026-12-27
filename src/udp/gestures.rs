use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

use crate::link::Frame;

/// Tudo o que está por confirmar tem de caber num pacote; o resto espera na fila, onde os
/// movimentos se juntam.
const WINDOW: usize = 1000;
/// Cabeçalho de cada gesto: tamanho (u16) e tipo (u8).
const HEAD: usize = 3;
/// Repete-se cedo e cada vez mais devagar: um clique sozinho não tem outro atrás que o leve.
const AGAIN: Duration = Duration::from_millis(10);
const SLOWEST: Duration = Duration::from_millis(160);

/// Gestos por ordem e sem falhas, sem esperar por uma ida e volta: cada pacote leva todos os
/// que o outro lado ainda não confirmou, por isso o seguinte traz o que se perdeu.
#[derive(Default)]
pub struct Gestures {
    /// Número do primeiro por confirmar.
    first: u64,
    pending: VecDeque<Frame>,
    bytes: usize,
    /// Próximo que se espera do outro lado.
    expected: u64,
    /// Há algo por dizer: um gesto novo ou uma confirmação.
    due: bool,
    repeats: u32,
    again: Option<Instant>,
}

impl Gestures {
    pub fn fits(data: &[u8]) -> bool {
        data.len() <= WINDOW / 4
    }

    pub fn full(&self) -> bool {
        self.bytes >= WINDOW * 3 / 4 - HEAD
    }

    pub fn push(&mut self, kind: u8, data: Vec<u8>) {
        self.bytes += HEAD + data.len();
        self.pending.push_back((kind, data));
        self.due = true;
    }

    /// Quando se repete, se nada mudar até lá.
    pub fn again(&self) -> Option<Instant> {
        self.again
    }

    /// O pacote a enviar agora, se for preciso algum.
    pub fn compose(&mut self) -> Option<Vec<u8>> {
        let late = self.again.is_some_and(|at| at <= Instant::now());
        if !self.due && !late {
            return None;
        }
        if late {
            self.repeats += 1;
        }
        self.due = false;
        self.again = (!self.pending.is_empty()).then(|| Instant::now() + (AGAIN * (1 << self.repeats.min(4))).min(SLOWEST));
        let mut packet = Vec::with_capacity(16 + self.bytes);
        packet.extend(self.expected.to_be_bytes());
        packet.extend(self.first.to_be_bytes());
        for (kind, data) in &self.pending {
            packet.extend((data.len() as u16).to_be_bytes());
            packet.push(*kind);
            packet.extend(data);
        }
        Some(packet)
    }

    /// Os gestos novos de um pacote, por ordem; `None` se está malformado, e então não vale nada.
    pub fn read(&mut self, packet: &[u8]) -> Option<Vec<Frame>> {
        let (confirmed, rest) = packet.split_first_chunk::<8>()?;
        let (first, mut rest) = rest.split_first_chunk::<8>()?;
        let (confirmed, mut number) = (u64::from_be_bytes(*confirmed), u64::from_be_bytes(*first));
        // Quem envia parte sempre do que não lhe foi confirmado: nunca salta à frente.
        if number > self.expected || confirmed > self.first + self.pending.len() as u64 {
            return None;
        }
        let (mut found, mut any) = (vec![], false);
        while !rest.is_empty() {
            let (head, tail) = rest.split_first_chunk::<HEAD>()?;
            let (data, tail) = tail.split_at_checked(u16::from_be_bytes([head[0], head[1]]) as usize)?;
            if number >= self.expected {
                found.push((head[2], data.to_vec()));
            }
            (number, rest, any) = (number.checked_add(1)?, tail, true);
        }
        self.expected += found.len() as u64;
        // Uma confirmação só não se confirma: seria uma conversa sem fim.
        self.due |= any;
        while self.first < confirmed {
            let (_, data) = self.pending.pop_front()?;
            self.bytes -= HEAD + data.len();
            self.first += 1;
            self.repeats = 0;
        }
        if self.pending.is_empty() {
            self.again = None;
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::frames::{BUTTON, KEY};

    #[tokio::test(start_paused = true)]
    async fn the_next_packet_brings_what_was_lost_and_nothing_arrives_twice() {
        let (mut here, mut there) = (Gestures::default(), Gestures::default());
        here.push(KEY, vec![0, 30, 1]);
        drop(here.compose().unwrap());
        here.push(BUTTON, vec![1, 16, 1]);
        let packet = here.compose().unwrap();
        assert_eq!(there.read(&packet).unwrap(), [(KEY, vec![0, 30, 1]), (BUTTON, vec![1, 16, 1])]);
        assert_eq!(there.read(&packet).unwrap(), []);
        // Sem nada atrás, repete-se sozinho até haver confirmação.
        assert!(here.compose().is_none());
        tokio::time::advance(AGAIN).await;
        assert_eq!(here.compose().unwrap().len(), packet.len());
        assert_eq!(here.read(&there.compose().unwrap()).unwrap(), []);
        assert!(here.again().is_none() && here.pending.is_empty() && here.bytes == 0);
        assert!(here.compose().is_none() && there.compose().is_none(), "a conversa acaba");
    }

    #[test]
    fn broken_packets_change_nothing() {
        let (mut here, mut there) = (Gestures::default(), Gestures::default());
        here.push(KEY, vec![0, 30, 1]);
        let good = here.compose().unwrap();
        for cut in 0..good.len() {
            assert!(cut == 16 || there.read(&good[..cut]).is_none(), "{cut}");
        }
        for (at, value) in [(0, 1), (8, 1), (15, 1), (16, 255), (17, 4)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(there.read(&bad).is_none(), "{at}");
        }
        assert_eq!(there.read(&good).unwrap().len(), 1);
    }
}
