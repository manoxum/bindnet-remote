//! Bater à porta: pacotes pequenos entre os dois que abrem caminho nos routers e dizem por que
//! endereço se passa nos dois sentidos. Vão assinados com o que só os dois sabem, por isso valem
//! também de um endereço que não vinha em ROUTES (um router que muda a porta a cada destino).
use anyhow::{Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::quic::keys::Fingerprint;

const MAGIC: &[u8; 4] = b"\0BND";
const TAG: usize = 16;
pub const SIZE: usize = 4 + 1 + 8 + TAG;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knock {
    /// «Estás aí?»
    Ask(u64),
    /// «Estou», com a volta da pergunta.
    Answer(u16),
}

/// A chave das assinaturas: os dois resumos, que só passaram pelo canal cifrado.
pub struct Key {
    first: Fingerprint,
    second: Fingerprint,
    mine: u64,
}

/// Os últimos bits do número contam as voltas: cada resposta diz a que pergunta responde, e assim
/// se mede o caminho. Quem só devolve o número tal como veio serve na mesma.
const TURNS: u32 = 16;

impl Key {
    pub fn new(mine: Fingerprint, theirs: Fingerprint) -> Result<Key> {
        let mut number = [0; 8];
        getrandom::fill(&mut number).ok().context("o sistema não dá números aleatórios")?;
        Ok(Key { first: mine.min(theirs), second: mine.max(theirs), mine: u64::from_be_bytes(number) >> TURNS << TURNS })
    }

    fn sign(&self, body: &[u8]) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&[self.first, self.second].concat()).expect("HMAC aceita qualquer tamanho");
        mac.update(b"bindnet-knock-v1");
        mac.update(body);
        mac
    }

    fn write(&self, kind: u8, number: u64) -> [u8; SIZE] {
        let mut packet = [0; SIZE];
        packet[..4].copy_from_slice(MAGIC);
        packet[4] = kind;
        packet[5..13].copy_from_slice(&number.to_be_bytes());
        let tag = self.sign(&packet[..13]).finalize().into_bytes();
        packet[13..].copy_from_slice(&tag[..TAG]);
        packet
    }

    pub fn ask(&self, turn: u16) -> [u8; SIZE] {
        self.write(1, self.mine | u64::from(turn))
    }

    pub fn answer(&self, number: u64) -> [u8; SIZE] {
        self.write(2, number)
    }

    /// `None` se não é dos dois, ou se é uma resposta a outra pergunta ou a própria pergunta de volta.
    pub fn read(&self, packet: &[u8]) -> Option<Knock> {
        if packet.len() != SIZE || packet[..4] != *MAGIC {
            return None;
        }
        self.sign(&packet[..13]).verify_truncated_left(&packet[13..]).ok()?;
        let number = u64::from_be_bytes(packet[5..13].try_into().ok()?);
        match packet[4] {
            1 if number >> TURNS != self.mine >> TURNS => Some(Knock::Ask(number)),
            2 if number >> TURNS == self.mine >> TURNS => Some(Knock::Answer(number as u16)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_of_them_are_heard() {
        let (a, b) = (Key::new([1; 32], [2; 32]).unwrap(), Key::new([2; 32], [1; 32]).unwrap());
        let ask = a.ask(7);
        assert_eq!(b.read(&ask), Some(Knock::Ask(a.mine | 7)));
        assert_eq!(a.read(&b.answer(a.mine | 7)), Some(Knock::Answer(7)));
        assert_eq!(a.read(&ask), None, "a própria pergunta de volta");
        assert_eq!(a.read(&b.answer(a.mine ^ 1 << TURNS)), None, "resposta a outra pergunta");
        assert_eq!(Key::new([1; 32], [3; 32]).unwrap().read(&ask), None, "de outro par");
        for at in 0..SIZE {
            let mut bad = ask;
            bad[at] ^= 1;
            assert_eq!(b.read(&bad), None, "{at}");
            assert_eq!(b.read(&ask[..at]), None);
        }
    }
}
