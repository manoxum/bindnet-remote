//! A imagem de um pedido, em quadrados de 64 píxeis. Só se manda o que mudou, sem perdas: quem carrega em «Sim» vê
//! exatamente o que o ajudante vai comparar.
mod pack;
mod sign;
mod stream;
mod target;

pub(super) use sign::local;
pub use sign::{over, refused};
pub(super) use stream::pieces;
pub use stream::{Board, Seen, whole};
pub use target::{Look, Prompt, Watch, covers};

/// O lado de um quadrado, em píxeis.
pub(crate) const TILE: usize = 64;
/// Um pedido nunca é maior do que isto, nem com o texto a 400 %.
pub const MAX_SIDE: usize = 2048;

/// Linhas de cima para baixo, azul, verde e vermelho.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}

impl Picture {
    /// De uma captura em BGRA; o quarto byte não conta. `None`: o tamanho não serve, ou é tudo da mesma cor.
    pub fn captured(width: usize, height: usize, bgra: &[u8]) -> Option<Self> {
        let (all, rest) = bgra.as_chunks::<4>();
        if !fits(width, height) || !rest.is_empty() || all.len() != width * height {
            return None;
        }
        let pixels: Vec<_> = all.iter().map(|[blue, green, red, _]| [*blue, *green, *red]).collect();
        // Uma captura que falhou vem toda preta: não é um pedido.
        pixels.iter().any(|one| *one != pixels[0]).then_some(Self { width, height, pixels })
    }

    fn blank(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![[0; 3]; width * height] }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn pixels(&self) -> &[[u8; 3]] {
        &self.pixels
    }

    pub(super) fn tiles(&self) -> usize {
        self.width.div_ceil(TILE) * self.height.div_ceil(TILE)
    }

    /// As linhas de um quadrado, como posições em `pixels`.
    fn rows(&self, tile: usize) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
        let (width, columns) = (self.width, self.width.div_ceil(TILE));
        let (left, top) = (tile % columns * TILE, tile / columns * TILE);
        let right = width.min(left + TILE);
        (top..self.height.min(top + TILE)).map(move |row| row * width + left..row * width + right)
    }

    /// Os quadrados diferentes; todos, se não houver com que comparar ou se o tamanho mudou.
    pub(super) fn changed(&self, before: Option<&Self>) -> Vec<usize> {
        let same = |other: &Self, tile| self.rows(tile).all(|row| self.pixels[row.clone()] == other.pixels[row]);
        let before = before.filter(|other| other.size() == self.size());
        (0..self.tiles()).filter(|tile| before.is_none_or(|other| !same(other, *tile))).collect()
    }
}

/// Não se escreve o que um pedido mostra.
impl std::fmt::Debug for Picture {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "Picture({}x{})", self.width, self.height)
    }
}

fn fits(width: usize, height: usize) -> bool {
    (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height)
}
