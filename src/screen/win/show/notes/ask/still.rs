//! O que mudou há pouco na imagem de um pedido, quadrado a quadrado, como o ajudante o conta
//! (`uac/src/view/answer/settle.rs`): o que mexe por baixo ou ao lado, longe do botão, não impede de carregar nele.
use std::time::{Duration, Instant};

use super::Shot;

/// O lado de um quadrado, igual ao do ajudante.
const TILE: usize = 64;

#[derive(Default)]
pub(super) struct Still {
    columns: usize,
    /// Quando cada quadrado ficou à vista como está.
    tiles: Vec<Option<Instant>>,
    /// Mudou, e ainda não se viu.
    waiting: Vec<bool>,
}

impl Still {
    /// Chegou `new`; `before`: a anterior, se tinha o mesmo tamanho.
    pub fn arrived(&mut self, before: Option<&Shot>, new: &Shot) {
        let (width, height) = (new.size.0 as usize, new.size.1 as usize);
        self.columns = width.div_ceil(TILE);
        let count = self.columns * height.div_ceil(TILE);
        let Some(before) = before.filter(|before| before.size == new.size && self.tiles.len() == count) else {
            (self.tiles, self.waiting) = (vec![None; count], vec![true; count]);
            return;
        };
        let rows = before.pixels.chunks(width * 4).zip(new.pixels.chunks(width * 4));
        for (row, (old, new)) in rows.enumerate().filter(|(_, (old, new))| old != new) {
            for (column, (old, new)) in old.chunks(TILE * 4).zip(new.chunks(TILE * 4)).enumerate() {
                self.waiting[row / TILE * self.columns + column] |= old != new;
            }
        }
    }

    /// Deixou de estar à vista, ou convém olhar outra vez: conta tudo como novo.
    pub fn forget(&mut self) {
        self.waiting.fill(true);
    }

    pub fn seen(&mut self, now: Instant) {
        for (tile, waiting) in self.tiles.iter_mut().zip(&mut self.waiting) {
            if std::mem::take(waiting) {
                *tile = Some(now);
            }
        }
    }

    /// Está quieto há este tempo; `point`: só ali, à volta e tudo o que fica por cima, onde estão o nome e o editor. O
    /// ajudante só confere à volta.
    pub fn since(&self, point: Option<(u16, u16)>, now: Instant, wait: Duration) -> bool {
        let quiet = |tile: usize| !self.waiting[tile] && self.tiles[tile].is_some_and(|at| now.saturating_duration_since(at) >= wait);
        let near = |tile: usize| {
            point.is_none_or(|(x, y)| {
                let (column, row) = (usize::from(x) / TILE, usize::from(y) / TILE);
                tile / self.columns < row || (tile % self.columns).abs_diff(column) <= 1 && (tile / self.columns).abs_diff(row) <= 1
            })
        };
        (0..self.tiles.len()).all(|tile| !near(tile) || quiet(tile))
    }
}
