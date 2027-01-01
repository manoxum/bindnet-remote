//! Uma imagem em pedaços que cabem na conversa cifrada, e o lado de quem os junta. Uma imagem incompleta nunca se
//! mostra, e qualquer coisa fora do sítio acaba com a sessão.
use super::pack::{MAX_PACKED, pack, unpack};
use super::{Picture, fits};
use crate::Refused;
use crate::view::MAX_PIECE;

const BEGIN: u8 = 1;
const TILES: u8 = 2;
const END: u8 = 3;
const OVER: u8 = 4;
const REFUSED: u8 = 5;

/// O pedido fechou: sem esta mensagem, quem vê lê «não se sabe o resultado».
pub fn over() -> Vec<u8> {
    vec![OVER]
}

/// O último clique não contou: o pedido já não é o que se viu.
pub fn refused() -> Vec<u8> {
    vec![REFUSED]
}

/// Uma imagem inteira, para quem ainda não tem nenhuma.
pub fn whole(number: u32, picture: &Picture) -> Vec<Vec<u8>> {
    pieces(number, None, picture)
}

/// O que falta a quem tem `before` para ficar com `picture`.
pub(in crate::view) fn pieces(number: u32, before: Option<&Picture>, picture: &Picture) -> Vec<Vec<u8>> {
    let tiles = picture.changed(before);
    let fresh = before.is_none_or(|before| before.size() != picture.size());
    let mut begin = vec![BEGIN];
    begin.extend(number.to_be_bytes());
    for value in [picture.width, picture.height, tiles.len()] {
        begin.extend((value as u16).to_be_bytes());
    }
    begin.push(fresh.into());
    let (mut all, mut piece) = (vec![begin], vec![TILES]);
    for tile in tiles {
        let rows: Vec<_> = picture.rows(tile).collect();
        let pixels: Vec<[u8; 3]> = rows.iter().flat_map(|row| &picture.pixels[row.clone()]).copied().collect();
        let packed = pack(&pixels, rows[0].len());
        if piece.len() + 4 + packed.len() > MAX_PIECE {
            all.push(std::mem::replace(&mut piece, vec![TILES]));
        }
        piece.extend((tile as u16).to_be_bytes());
        piece.extend((packed.len() as u16).to_be_bytes());
        piece.extend(packed);
    }
    if piece.len() > 1 {
        all.push(piece);
    }
    all.push(vec![END]);
    all
}

/// O que um pedaço trouxe a quem vê.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// Ainda nada de novo.
    Nothing,
    /// Uma imagem completa, com este número, pronta a mostrar.
    Picture(u32),
    Refused,
    Over,
}

struct Coming {
    number: u32,
    picture: Picture,
    missing: usize,
    had: Vec<bool>,
}

/// As imagens, do lado de quem vê.
#[derive(Default)]
pub struct Board {
    last: u32,
    picture: Option<Picture>,
    coming: Option<Coming>,
}

impl Board {
    /// A última imagem completa.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    /// O conteúdo já decifrado. Com erro, a conversa fecha-se e a janela larga a imagem.
    pub fn take(&mut self, content: &[u8]) -> Result<Seen, Refused> {
        let Some((kind, rest)) = content.split_first() else { return Ok(Seen::Nothing) };
        let done = match (*kind, &mut self.coming) {
            (BEGIN, None) => self.begin(rest).map(|()| Seen::Nothing),
            (TILES, Some(coming)) => coming.fill(rest).map(|()| Seen::Nothing),
            (END, Some(coming)) if rest.is_empty() && coming.missing == 0 => self.coming.take().map(|coming| {
                (self.last, self.picture) = (coming.number, Some(coming.picture));
                Seen::Picture(coming.number)
            }),
            (OVER, _) if rest.is_empty() => Some(Seen::Over),
            (REFUSED, None) if rest.is_empty() => Some(Seen::Refused),
            _ => None,
        };
        done.ok_or(Refused::Malformed)
    }

    fn begin(&mut self, about: &[u8]) -> Option<()> {
        let (number, about) = about.split_first_chunk::<4>()?;
        let number = u32::from_be_bytes(*number);
        let &[w1, w0, h1, h0, c1, c0, fresh] = about else { return None };
        let [width, height, missing] = [[w1, w0], [h1, h0], [c1, c0]].map(|two| usize::from(u16::from_be_bytes(two)));
        if number != self.last.checked_add(1)? || !fits(width, height) || fresh > 1 {
            return None;
        }
        let picture = if fresh == 1 { Picture::blank(width, height) } else { self.picture.clone().filter(|old| old.size() == (width, height))? };
        let tiles = picture.tiles();
        // De novo, têm de vir todos: nada do que lá estava fica à vista.
        if missing > tiles || (fresh == 1 && missing != tiles) {
            return None;
        }
        self.coming = Some(Coming { number, picture, missing, had: vec![false; tiles] });
        Some(())
    }
}

impl Coming {
    fn fill(&mut self, mut tiles: &[u8]) -> Option<()> {
        while !tiles.is_empty() {
            let (&[t1, t0, l1, l0], rest) = tiles.split_first_chunk::<4>()?;
            let (tile, length) = (usize::from(u16::from_be_bytes([t1, t0])), usize::from(u16::from_be_bytes([l1, l0])));
            let (packed, rest) = rest.split_at_checked(length).filter(|_| length <= MAX_PACKED)?;
            if std::mem::replace(self.had.get_mut(tile)?, true) {
                return None;
            }
            self.missing = self.missing.checked_sub(1)?;
            let rows: Vec<_> = self.picture.rows(tile).collect();
            let width = rows.first()?.len();
            let pixels = unpack(packed, width, width * rows.len())?;
            for (row, line) in rows.into_iter().zip(pixels.chunks(width)) {
                self.picture.pixels[row].copy_from_slice(line);
            }
            tiles = rest;
        }
        Some(())
    }
}
