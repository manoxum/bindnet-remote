use std::collections::VecDeque;

use crate::link::Frame;

/// Com perdas, cada pacote leva também os dois sons anteriores (10 ms): o que falta chega com o
/// seguinte, sem repetir pedidos nem esperar por eles.
const COPIES: usize = 2;

#[derive(Default)]
pub struct Speaking {
    next: u64,
    last: VecDeque<Vec<u8>>,
}

impl Speaking {
    /// O pacote com este som; `lossy`: a rede anda a perder pacotes. `room`: o que lá cabe.
    pub fn compose(&mut self, data: Vec<u8>, lossy: bool, room: usize) -> Vec<u8> {
        self.last.push_back(data);
        self.next += 1;
        if self.last.len() > COPIES + 1 {
            self.last.pop_front();
        }
        let size = |sounds: &[Vec<u8>]| 8 + sounds.iter().map(|data| 2 + data.len()).sum::<usize>();
        let sounds = self.last.make_contiguous();
        let from = if lossy && size(sounds) <= room { 0 } else { sounds.len() - 1 };
        let sounds = &sounds[from..];
        let mut packet = Vec::with_capacity(size(sounds));
        packet.extend((self.next - sounds.len() as u64).to_be_bytes());
        for data in sounds {
            packet.extend((data.len() as u16).to_be_bytes());
            packet.extend(data);
        }
        packet
    }
}

#[derive(Default)]
pub struct Hearing {
    next: u64,
}

impl Hearing {
    /// O que se ouve de um pacote, em molduras deste tipo; um pacote partido é silêncio.
    pub fn frames(&mut self, kind: u8, packet: &[u8]) -> Vec<Frame> {
        self.read(packet).unwrap_or_default().into_iter().map(|data| (kind, data)).collect()
    }

    /// Os sons ainda não ouvidos, por ordem. O que se perdeu de vez salta-se.
    pub fn read(&mut self, packet: &[u8]) -> Option<Vec<Vec<u8>>> {
        let (number, mut rest) = packet.split_first_chunk::<8>()?;
        let (mut number, mut found) = (u64::from_be_bytes(*number), vec![]);
        while !rest.is_empty() {
            let (size, tail) = rest.split_first_chunk::<2>()?;
            let (data, tail) = tail.split_at_checked(u16::from_be_bytes(*size) as usize)?;
            if number >= self.next {
                found.push(data.to_vec());
            }
            (number, rest) = (number.checked_add(1)?, tail);
        }
        self.next = self.next.max(number);
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_lost_in_a_row_are_still_heard_in_order() {
        let (mut speaking, mut hearing, mut heard) = (Speaking::default(), Hearing::default(), vec![]);
        for n in 0..10u8 {
            let packet = speaking.compose(vec![n; 80], true, 1000);
            if ![3, 4, 7].contains(&n) {
                heard.extend(hearing.read(&packet).unwrap().into_iter().map(|data| data[0]));
            }
        }
        assert_eq!(heard, (0..10).collect::<Vec<_>>());
        // Sem perdas, ou sem espaço, vai um de cada vez.
        assert_eq!((speaking.compose(vec![0; 80], false, 1000).len(), speaking.compose(vec![0; 80], true, 200).len()), (90, 90));
    }

    #[test]
    fn broken_packets_are_silence() {
        let good = Speaking::default().compose(vec![1; 5], true, 1000);
        for cut in (0..good.len()).filter(|cut| *cut != 8) {
            assert!(Hearing::default().read(&good[..cut]).is_none(), "{cut}");
        }
        let end = [&u64::MAX.to_be_bytes()[..], &[0, 0]].concat();
        assert!(Hearing::default().read(&end).is_none());
    }
}
