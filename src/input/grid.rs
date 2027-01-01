//! A grelha à volta deste computador, que está em (0, 0): que célula se segue.
use crate::wire::frames::Side;

pub type Cell = (i64, i64);
pub const HOME: Cell = (0, 0);

/// Célula de um nó; um painel antigo só manda a borda e a ordem nela.
pub fn cell(x: i64, y: i64, side: &str, position: i64) -> Option<Cell> {
    if (x, y) != HOME {
        return Some((x, y));
    }
    let far = position.max(0) + 1;
    Some(match Side::from_name(side)? {
        Side::Left => (-far, 0),
        Side::Right => (far, 0),
        Side::Top => (0, -far),
        Side::Bottom => (0, far),
    })
}

/// A célula a seguir a `from` na direção `side`, entre as que há: só na mesma fila, a mais
/// perto. Saltam-se assim os buracos e os nós desligados, mas nunca se muda de fila.
pub fn next(cells: impl IntoIterator<Item = Cell>, from: Cell, side: Side) -> Option<Cell> {
    let ahead = |(x, y): Cell| match side {
        Side::Left => (y == from.1).then_some(from.0 - x),
        Side::Right => (y == from.1).then_some(x - from.0),
        Side::Top => (x == from.0).then_some(from.1 - y),
        Side::Bottom => (x == from.0).then_some(y - from.1),
    };
    let found = cells.into_iter().filter_map(|cell| Some((ahead(cell).filter(|far| *far > 0)?, cell)));
    found.min().map(|(_, cell)| cell)
}

/// Parte de cada borda, junto aos cantos, por onde se passa em diagonal.
pub const CORNER: f64 = 0.05;

/// Para onde se vai ao sair por `side` à altura `at`, e a altura por onde se entra lá. Junto
/// a um canto vai-se para o nó em diagonal, se só assim se lá chegar: entra-se pelo canto
/// oposto. `taken` são os outros ecrãs por onde também se passa, sem serem destino daqui.
pub fn step(cells: &[Cell], taken: &[Cell], from: Cell, side: Side, at: f64) -> Option<(Cell, f64)> {
    let end = if at < CORNER {
        -1
    } else if at > 1.0 - CORNER {
        1
    } else {
        0
    };
    if end != 0 {
        let toward = match side {
            Side::Left => (-1, end),
            Side::Right => (1, end),
            Side::Top => (end, -1),
            Side::Bottom => (end, 1),
        };
        // Com um ecrã a fazer a esquina, passa-se por ele: o canto não abre outra saída.
        let around = |to: Cell| [(from.0, to.1), (to.0, from.1)].iter().any(|cell| cells.contains(cell) || taken.contains(cell));
        if let Some(cell) = diagonal(cells, from, toward).filter(|cell| !around(*cell)) {
            return Some((cell, if end < 0 { 1.0 - CORNER / 2.0 } else { CORNER / 2.0 }));
        }
    }
    // Um ecrã daqui pelo meio não se salta: é a ele que se vai, e disso trata o sistema.
    next(cells.iter().chain(taken).copied(), from, side).filter(|cell| cells.contains(cell)).map(|cell| (cell, at))
}

/// Sai-se de `from` por algum ponto da borda `side`: a direito ou por um dos cantos?
pub fn leads(cells: &[Cell], taken: &[Cell], from: Cell, side: Side) -> bool {
    [0.0, 0.5, 1.0].into_iter().any(|at| step(cells, taken, from, side, at).is_some())
}

/// A célula mais perto no quadrante `toward`, preferindo a diagonal exata.
fn diagonal(cells: &[Cell], from: Cell, toward: (i64, i64)) -> Option<Cell> {
    let offset = |(x, y): Cell| ((x - from.0) * toward.0, (y - from.1) * toward.1);
    let quadrant = cells.iter().copied().filter(|cell| offset(*cell).0 > 0 && offset(*cell).1 > 0);
    quadrant.min_by_key(|cell| {
        let (x, y) = offset(*cell);
        (x.max(y), (x - y).abs())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_a_chain_both_ways() {
        // A <-> B <-> 0 <-> C <-> D
        let cells = [(-2, 0), (-1, 0), HOME, (1, 0), (2, 0)];
        let step = |from, side| next(cells, from, side);
        assert_eq!(step(HOME, Side::Left), Some((-1, 0)));
        assert_eq!(step((-1, 0), Side::Left), Some((-2, 0)));
        assert_eq!(step((-2, 0), Side::Left), None);
        assert_eq!(step((-2, 0), Side::Right), Some((-1, 0)));
        assert_eq!(step(HOME, Side::Right), Some((1, 0)));
        assert_eq!(step((2, 0), Side::Left), Some((1, 0)));
        assert_eq!(step(HOME, Side::Top), None);
    }

    #[test]
    fn skips_gaps_but_never_changes_row() {
        assert_eq!(next([(3, 0), (1, 1)], HOME, Side::Right), Some((3, 0)));
        assert_eq!(next([(1, -1), (1, 1)], HOME, Side::Right), None);
        assert_eq!(next([HOME], (1, 1), Side::Left), None);
        // Nem se salta por cima de um monitor daqui.
        assert_eq!(step(&[(2, 0)], &[HOME, (1, 0)], HOME, Side::Right, 0.5), None);
        assert_eq!(step(&[(2, 0)], &[HOME, (1, 0)], (1, 0), Side::Right, 0.5), Some(((2, 0), 0.5)));
    }

    #[test]
    fn a_node_below_the_second_screen_is_left_only_by_the_top() {
        // este (0, 0) | HDMI-1 (1, 0), e o celular por baixo do HDMI-1.
        let (screens, phone) = ([HOME, (1, 0)], (1, 1));
        for at in [0.0, 0.01, 0.5, 0.99, 1.0] {
            assert_eq!(step(&screens, &[], phone, Side::Top, at), Some(((1, 0), at)));
            for side in [Side::Left, Side::Right, Side::Bottom] {
                assert_eq!(step(&screens, &[], phone, side, at), None, "{side:?} {at}");
            }
        }
        // E só se lá entra por baixo do HDMI-1.
        let into = |from| [Side::Left, Side::Right, Side::Top, Side::Bottom].map(|side| leads(&[phone], &screens, from, side));
        assert_eq!((into(HOME), into((1, 0))), ([false; 4], [false, false, false, true]));
    }

    #[test]
    fn a_corner_leads_to_the_diagonal_when_nothing_else_does() {
        let cells = [HOME, (1, 0), (1, -1), (-1, 1)];
        assert_eq!(step(&cells, &[], HOME, Side::Right, 0.5), Some(((1, 0), 0.5)));
        // Há um ecrã na esquina: o canto segue a direito, ou não leva a lado nenhum.
        assert_eq!(step(&cells, &[], HOME, Side::Right, 0.01), Some(((1, 0), 0.01)));
        assert_eq!(step(&cells, &[], HOME, Side::Top, 0.99), None);
        // Sem ele, passa-se em diagonal e volta-se pelo canto por onde se entrou.
        let (there, at) = step(&cells, &[], HOME, Side::Bottom, 0.0).unwrap();
        assert!(there == (-1, 1) && at > 0.95);
        assert_eq!(step(&cells, &[], there, Side::Top, at).map(|to| to.0), Some(HOME));
        assert!(leads(&cells, &[], HOME, Side::Left) && !leads(&cells, &[], HOME, Side::Top));
        assert_eq!(step(&cells, &[], HOME, Side::Left, 0.5), None);
    }

    #[test]
    fn an_old_panel_only_sends_the_side() {
        assert_eq!(cell(0, 0, "left", 1), Some((-2, 0)));
        assert_eq!(cell(2, -1, "left", 0), Some((2, -1)));
        assert_eq!(cell(0, 0, "", 0), None);
    }
}
