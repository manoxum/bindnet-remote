//! Molduras grandes em pedaços. Uma imagem de 300 KB no Wi-Fi demora mais de 50 ms a sair e, inteira,
//! uma tecla esperava por ela toda; assim passa entre dois pedaços.
use std::sync::atomic::Ordering;

use anyhow::{Result, ensure};

use super::Link;
use crate::link::Frame;
use crate::wire::conn::Writer;
use crate::wire::frames::{CHUNK, MAX_FRAME, PIECE, TUNNEL_DATA, VIDEO};

const SIZE: usize = 8 << 10;
const FIRST: u8 = 1;
const LAST: u8 = 2;

impl Link {
    /// Só o que já cede a vez ao controle: um texto copiado tem de chegar antes das teclas que o colam.
    pub(super) fn cuts(&self, kind: u8, size: usize) -> bool {
        matches!(kind, VIDEO | CHUNK | TUNNEL_DATA) && size > SIZE && self.pieces.load(Ordering::Relaxed)
    }

    pub(super) async fn put_in_pieces(&self, writer: &mut Writer, kind: u8, data: &[u8]) -> bool {
        for piece in cut(kind, data) {
            while let Some((kind, data)) = self.queue.urgent_now() {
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
fn cut(kind: u8, data: &[u8]) -> impl Iterator<Item = Vec<u8>> {
    let last = data.len().div_ceil(SIZE).max(1) - 1;
    data.chunks(SIZE).enumerate().map(move |(at, part)| {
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
            ensure!(kind != PIECE, "pedaço dentro de pedaço");
            (self.kind, rest) = (Some(kind), data);
        }
        ensure!(self.data.len() + rest.len() <= MAX_FRAME, "moldura demasiado grande");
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

    #[test]
    fn a_frame_comes_back_whole() {
        for size in [1, SIZE, SIZE + 1, 5 * SIZE + 7] {
            let data: Vec<u8> = (0..size).map(|at| at as u8).collect();
            let mut pile = Pile::default();
            let mut whole = vec![];
            for piece in cut(VIDEO, &data) {
                assert!(piece.len() <= SIZE + 2 && whole.is_empty());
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
        for piece in [vec![], vec![FIRST], vec![0, 1], vec![LAST], vec![8 | FIRST, VIDEO], vec![FIRST | LAST, PIECE, 1]] {
            assert!(Pile::default().add(piece.clone()).is_err(), "{piece:?}");
        }
        assert!(start().add(vec![FIRST, VIDEO, 1]).is_err(), "outra a meio");
        let mut pile = start();
        let full = (0..=MAX_FRAME / (1 << 20)).map(|_| pile.add([&[0u8][..], &vec![0; 1 << 20]].concat())).any(|added| added.is_err());
        assert!(full && pile.data.len() <= MAX_FRAME, "sem limite, enchia a memória");
    }
}
