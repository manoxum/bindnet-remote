//! Molduras grandes em pedaços. Uma imagem de 300 KB no Wi-Fi demora mais de 50 ms a sair e, inteira,
//! uma tecla esperava por ela toda; assim passa entre dois pedaços.
use std::sync::atomic::Ordering;

use anyhow::{Context, Result, ensure};

use super::Link;
use crate::link::Frame;
use crate::wire::conn::Writer;
use crate::wire::frames::{CHUNK, CLIPBOARD, MAX_CLIPBOARD, MAX_FRAME, PIECE, TUNNEL_DATA, UAC_VIEW, VIDEO};

/// Quanto uma tecla espera, no pior caso, atrás de um pedaço: no Bluetooth (perto de 200 KB/s) são
/// cinco milissegundos; no cabo e no hotspot, décimas.
const RADIO: usize = 1 << 10;
const CABLE: usize = 2 << 10;
const NEAR: usize = 4 << 10;
const FAR: usize = 8 << 10;
/// O maior pedaço da imagem de um UAC, com folga.
const MAX_SEEN: usize = 64 << 10;
const FIRST: u8 = 1;
const LAST: u8 = 2;

/// O que se deixa cortar: o que já cede a vez ao controle, e um texto copiado grande. Mais nada pode
/// vir em pedaços, para nenhum outro tipo fugir ao seu próprio limite. Devolve o maior tamanho.
fn most(kind: u8) -> Option<usize> {
    match kind {
        VIDEO | CHUNK | TUNNEL_DATA => Some(MAX_FRAME),
        CLIPBOARD => Some(MAX_CLIPBOARD),
        UAC_VIEW => Some(MAX_SEEN),
        _ => None,
    }
}

impl Link {
    fn piece(&self) -> usize {
        match self.medium.kind {
            "bluetooth" => RADIO,
            "usb" => CABLE,
            "network" => NEAR,
            _ => FAR,
        }
    }

    pub(super) fn cuts(&self, kind: u8, size: usize) -> bool {
        most(kind).is_some_and(|most| size <= most) && size > self.piece() && self.pieces.load(Ordering::Relaxed)
    }

    pub(super) async fn put_in_pieces(&self, writer: &mut Writer, kind: u8, data: &[u8]) -> bool {
        for piece in cut(kind, data, self.piece()) {
            while let Some((kind, data)) = self.queue.between(self.piece(), kind == CLIPBOARD) {
                self.carried(kind, &data);
                if !self.put(writer, kind, &data).await {
                    return false;
                }
            }
            if !self.put(writer, PIECE, &piece).await {
                return false;
            }
        }
        true
    }
}

/// Marcas, o tipo no primeiro, e os dados.
fn cut(kind: u8, data: &[u8], size: usize) -> impl Iterator<Item = Vec<u8>> {
    let last = data.len().div_ceil(size).max(1) - 1;
    data.chunks(size).enumerate().map(move |(at, part)| {
        let mut piece = Vec::with_capacity(2 + part.len());
        piece.push(if at == 0 { FIRST } else { 0 } | if at == last { LAST } else { 0 });
        if at == 0 {
            piece.push(kind);
        }
        piece.extend(part);
        piece
    })
}

/// A moldura que está a chegar em pedaços: uma de cada vez em cada canal.
#[derive(Default)]
pub struct Pile {
    kind: Option<u8>,
    data: Vec<u8>,
}

impl Pile {
    /// A moldura inteira, quando chega o último pedaço.
    pub fn add(&mut self, piece: Vec<u8>) -> Result<Option<Frame>> {
        let Some((&marks, mut rest)) = piece.split_first() else { anyhow::bail!("pedaço vazio") };
        ensure!(marks & !(FIRST | LAST) == 0 && (marks & FIRST != 0) == self.kind.is_none(), "pedaço fora de ordem");
        if marks & FIRST != 0 {
            let Some((&kind, data)) = rest.split_first() else { anyhow::bail!("pedaço sem tipo") };
            (self.kind, rest) = (Some(kind), data);
        }
        let most = self.kind.and_then(most).context("este tipo não vem em pedaços")?;
        ensure!(self.data.len() + rest.len() <= most, "moldura demasiado grande");
        self.data.extend(rest);
        if marks & LAST == 0 {
            return Ok(None);
        }
        Ok(self.kind.take().map(|kind| (kind, std::mem::take(&mut self.data))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::frames::KEY;

    #[test]
    fn a_frame_comes_back_whole() {
        for size in [1, NEAR, NEAR + 1, 5 * NEAR + 7] {
            let data: Vec<u8> = (0..size).map(|at| at as u8).collect();
            let mut pile = Pile::default();
            let mut whole = vec![];
            for piece in cut(VIDEO, &data, NEAR) {
                assert!(piece.len() <= NEAR + 2 && whole.is_empty());
                whole.extend(pile.add(piece).unwrap());
            }
            assert_eq!(whole, [(VIDEO, data)]);
        }
    }

    #[test]
    fn malformed_pieces_end_the_link() {
        let start = || {
            let mut pile = Pile::default();
            assert!(pile.add(vec![FIRST, VIDEO, 1]).unwrap().is_none());
            pile
        };
        for piece in [vec![], vec![FIRST], vec![0, 1], vec![LAST], vec![8 | FIRST, VIDEO], vec![FIRST | LAST, PIECE, 1], vec![FIRST | LAST, KEY, 0, 30, 1]] {
            assert!(Pile::default().add(piece.clone()).is_err(), "{piece:?}");
        }
        assert!(start().add(vec![FIRST, VIDEO, 1]).is_err(), "outra a meio");
        let mut pile = start();
        let full = (0..=MAX_FRAME / (1 << 20)).map(|_| pile.add([&[0u8][..], &vec![0; 1 << 20]].concat())).any(|added| added.is_err());
        assert!(full && pile.data.len() <= MAX_FRAME, "sem limite, enchia a memória");
    }

    #[test]
    fn a_copied_text_keeps_its_own_limit() {
        let mut pile = Pile::default();
        assert!(pile.add([&[FIRST, CLIPBOARD][..], &vec![b'a'; MAX_CLIPBOARD]].concat()).unwrap().is_none());
        assert!(pile.add(vec![LAST, b'a']).is_err());
    }
}
