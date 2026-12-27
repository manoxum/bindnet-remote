//! Um ladrilho que ocupa várias células, e onde o monitor extra deve ficar.
use super::grid::{CORNER, Cell};
use crate::ipc::Cells;
use crate::wire::frames::Side;

/// Retângulo de células de um ladrilho: origem, colunas e linhas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub origin: Cell,
    pub size: (i64, i64),
}

impl Span {
    pub fn new(origin: Cell, w: i64, h: i64) -> Span {
        Span { origin, size: (w.clamp(1, 5), h.clamp(1, 5)) }
    }

    pub fn cells(self) -> impl Iterator<Item = Cell> {
        let Span { origin: (x, y), size: (w, h) } = self;
        (0..w).flat_map(move |column| (0..h).map(move |row| (x + column, y + row)))
    }

    /// Posição (0 a 1) no ladrilho inteiro de quem entra em `cell` à altura `at` dela.
    pub fn enter(self, cell: Cell, side: Side, at: f64) -> f64 {
        let (index, count) = if side.vertical() { (cell.1 - self.origin.1, self.size.1) } else { (cell.0 - self.origin.0, self.size.0) };
        (index as f64 + at) / count as f64
    }

    /// O contrário, ao sair por `side` à altura `at`: de que célula se sai e a que altura
    /// dela. Só nas pontas do ladrilho é que se está num canto.
    pub fn leave(self, side: Side, at: f64) -> (Cell, f64) {
        let count = if side.vertical() { self.size.1 } else { self.size.0 };
        let position = at.clamp(0.0, 0.9999) * count as f64;
        let index = position.floor() as i64;
        let mut inner = position - index as f64;
        if at > CORNER && at < 1.0 - CORNER {
            inner = inner.clamp(CORNER, 1.0 - CORNER);
        }
        let ((x, y), (w, h)) = (self.origin, self.size);
        let cell = match side {
            Side::Left => (x, y + index),
            Side::Right => (x + w - 1, y + index),
            Side::Top => (x + index, y),
            Side::Bottom => (x + index, y + h - 1),
        };
        (cell, inner)
    }
}

/// Onde o monitor extra deve ficar.
#[derive(Default, Clone)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Wanted {
    pub side: Option<Side>,
    /// (0, 0) = sem célula: vale o lado.
    pub cell: (i64, i64),
    /// Colunas e linhas que ocupa.
    pub size: (i64, i64),
    /// Células em que os monitores deste computador foram postos.
    pub saved: Cells,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_tile_is_entered_from_two_screens() {
        // O nó ocupa as duas células por baixo deste computador e do monitor à direita.
        let span = Span::new((0, 1), 2, 1);
        assert_eq!(span.cells().collect::<Vec<_>>(), [(0, 1), (1, 1)]);
        assert_eq!(span.enter((0, 1), Side::Bottom, 0.5), 0.25);
        assert_eq!(span.enter((1, 1), Side::Bottom, 0.5), 0.75);
        assert_eq!(span.leave(Side::Top, 0.25), ((0, 1), 0.5));
        assert_eq!(span.leave(Side::Top, 0.75), ((1, 1), 0.5));
        assert_eq!(span.leave(Side::Right, 0.3), ((1, 1), 0.3));
    }
}
