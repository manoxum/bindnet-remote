//! O que mudou há pouco na imagem que a pessoa tem à frente. Um clique dado a pensar na anterior não pode cair num
//! botão que acabou de aparecer no mesmo sítio.
use std::time::{Duration, Instant};

use crate::view::picture::{Picture, TILE};

/// O tempo para a pessoa dar pelo que mudou.
const NOTICE: Duration = Duration::from_millis(300);

pub(super) struct Settle {
    /// Quando mudou cada quadrado, com a imagem já à vista.
    tiles: Vec<Option<Instant>>,
    columns: usize,
    last: Instant,
}

impl Settle {
    /// A primeira imagem, ou uma de outro tamanho: tudo é novo.
    pub fn new(picture: &Picture, now: Instant) -> Self {
        Self { tiles: vec![Some(now); picture.tiles()], columns: picture.size().0.div_ceil(TILE), last: now }
    }

    pub fn change(&mut self, tiles: &[usize], now: Instant) {
        self.last = now;
        for tile in tiles {
            self.tiles[*tile] = Some(now);
        }
    }

    /// Nem o quadrado deste ponto nem os que lhe tocam mudaram há pouco.
    pub fn still_at(&self, x: u16, y: u16, now: Instant) -> bool {
        let (column, row) = (usize::from(x) / TILE, usize::from(y) / TILE);
        self.tiles.iter().enumerate().all(|(tile, changed)| {
            let near = (tile % self.columns).abs_diff(column) <= 1 && (tile / self.columns).abs_diff(row) <= 1;
            !near || changed.is_none_or(|at| now.saturating_duration_since(at) >= NOTICE)
        })
    }

    /// Nada mudou há pouco: uma tecla não diz onde cai.
    pub fn still(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last) >= NOTICE
    }
}
