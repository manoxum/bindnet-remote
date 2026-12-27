//! Põe o monitor extra junto ao monitor físico da célula vizinha, sem mexer nos outros.
use super::arrange::next_to;
use super::place::Rect;
use crate::input::span::Wanted;
use crate::wire::frames::Side;

type Cell = (i64, i64);

/// Célula de cada monitor físico: a gravada ou a que segue a ordem do sistema,
/// com o principal em (0, 0).
fn cells(names: &[Vec<String>], rects: &[Rect], (ours, primary): (usize, usize), wanted: &Wanted) -> Vec<(usize, Cell)> {
    let physical: Vec<usize> = (0..rects.len()).filter(|at| *at != ours).collect();
    let saved = |at: usize| names[at].iter().find_map(|name| wanted.saved.get(name)).map(|spot| (spot.x, spot.y));
    let centre = |at: usize| (rects[at].0 + rects[at].2 / 2, rects[at].1 + rects[at].3 / 2);
    let main = if primary != ours { primary } else { physical.first().copied().unwrap_or(0) };
    physical
        .iter()
        .map(|&at| {
            let (dx, dy) = (i64::from(centre(at).0 - centre(main).0), i64::from(centre(at).1 - centre(main).1));
            let sideways = dx.abs() * i64::from(rects[main].3) >= dy.abs() * i64::from(rects[main].2);
            let derived = if sideways { (dx.signum(), 0) } else { (0, dy.signum()) };
            (at, saved(at).unwrap_or(if at == main { (0, 0) } else { derived }))
        })
        .collect()
}

pub fn spots(names: &[Vec<String>], rects: &[Rect], (ours, primary): (usize, usize), wanted: &Wanted) -> Vec<(i32, i32)> {
    let mut spots: Vec<(i32, i32)> = rects.iter().map(|rect| (rect.0, rect.1)).collect();
    let (x, y) = wanted.cell;
    // O vizinho mais perto; empatados, o da mesma coluna (fica por cima ou por baixo dele).
    let nearest =
        cells(names, rects, (ours, primary), wanted).into_iter().min_by_key(|(_, cell)| ((cell.0 - x).abs() + (cell.1 - y).abs(), (cell.0 - x).abs()));
    let Some((anchor, from)) = nearest else { return spots };
    let (own, step) = ((rects[ours].2, rects[ours].3), (x - from.0, y - from.1));
    spots[ours] = next_to(rects[anchor], own, step);
    // Um ladrilho largo ou alto fica ao meio dos monitores que abrange, a tocar neles todos.
    let (w, h) = (wanted.size.0.max(1), wanted.size.1.max(1));
    let beside: Vec<Rect> = cells(names, rects, (ours, primary), wanted)
        .into_iter()
        .filter(|(_, cell)| if step.0 == 0 { cell.1 == from.1 && (x..x + w).contains(&cell.0) } else { cell.0 == from.0 && (y..y + h).contains(&cell.1) })
        .map(|(at, _)| rects[at])
        .collect();
    if beside.len() > 1 && (step.0 == 0 || step.1 == 0) {
        if step.0 == 0 {
            let (left, right) = (beside.iter().map(|r| r.0).min().unwrap_or(0), beside.iter().map(|r| r.0 + r.2).max().unwrap_or(0));
            spots[ours].0 = left + (right - left - own.0) / 2;
        } else {
            let (top, bottom) = (beside.iter().map(|r| r.1).min().unwrap_or(0), beside.iter().map(|r| r.1 + r.3).max().unwrap_or(0));
            spots[ours].1 = top + (bottom - top - own.1) / 2;
        }
    }
    let (left, top) = (spots.iter().map(|spot| spot.0).min().unwrap_or(0), spots.iter().map(|spot| spot.1).min().unwrap_or(0));
    spots.iter().map(|(x, y)| (x - left, y - top)).collect()
}

/// Posições com o monitor `ours` encostado ao lado pedido do ecrã mais extremo desse lado.
/// O GNOME exige que a disposição comece em (0, 0).
pub fn beyond(rects: &[Rect], ours: usize, side: Side) -> Vec<(i32, i32)> {
    let mut spots: Vec<(i32, i32)> = rects.iter().map(|rect| (rect.0, rect.1)).collect();
    let others = rects.iter().enumerate().filter(|(index, _)| *index != ours).map(|(_, rect)| *rect);
    let edge = others.min_by_key(|&(x, y, width, height)| match side {
        Side::Left => x,
        Side::Right => -(x + width),
        Side::Top => y,
        Side::Bottom => -(y + height),
    });
    let Some((x, y, width, height)) = edge else { return spots };
    let (_, _, own_width, own_height) = rects[ours];
    spots[ours] = match side {
        Side::Left => (x - own_width, y),
        Side::Right => (x + width, y),
        Side::Top => (x, y - own_height),
        Side::Bottom => (x, y + height),
    };
    let (left, top) = (spots.iter().map(|spot| spot.0).min().unwrap_or(0), spots.iter().map(|spot| spot.1).min().unwrap_or(0));
    spots.iter().map(|(x, y)| (x - left, y - top)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_cell() {
        let names = vec![vec!["eDP-1".to_string()], vec!["HDMI-1".to_string()], vec!["Meta-0".to_string()]];
        let screens = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080), (3840, 0, 800, 600)];
        let at = |cell| spots(&names, &screens, (2, 0), &Wanted { cell, ..Wanted::default() })[2];
        // Por baixo do HDMI-1, por baixo do principal, e no canto de baixo à esquerda.
        assert_eq!(at((1, 1)), (1920, 1080));
        assert_eq!(at((0, 1)), (0, 1080));
        assert_eq!(at((-1, 1)), (0, 930));
        assert_eq!(at((2, 0)), (3840, 0));
        // Duas colunas por baixo: ao meio dos dois monitores.
        let wide = Wanted { cell: (0, 1), size: (2, 1), ..Wanted::default() };
        assert_eq!(spots(&names, &screens, (2, 0), &wide)[2], (1520, 1080));
    }

    #[test]
    fn goes_to_the_chosen_side() {
        let screens = [(0, 0, 1920, 1080), (1920, 0, 800, 600)];
        assert_eq!(beyond(&screens, 1, Side::Left), [(800, 0), (0, 0)]);
        assert_eq!(beyond(&screens, 1, Side::Right), [(0, 0), (1920, 0)]);
        assert_eq!(beyond(&screens, 1, Side::Top), [(0, 600), (0, 0)]);
        assert_eq!(beyond(&screens, 1, Side::Bottom), [(0, 0), (0, 1080)]);
        assert_eq!(beyond(&screens[..1], 0, Side::Left), [(0, 0)]);
    }
}
