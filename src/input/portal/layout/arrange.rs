//! A disposição dos monitores deste computador, como foi posta na grelha do painel.
use std::sync::Mutex;
use std::time::Duration;

use anyhow::Result;

use super::place::{self, Rect, STEADY};
use crate::ipc::Cells;

/// Nome que o GNOME dá aos monitores virtuais.
const VIRTUAL: &str = "Meta-";

/// As células dos nós: o que fica entre dois monitores daqui.
static NODES: Mutex<Vec<(i64, i64)>> = Mutex::new(vec![]);

fn nodes() -> Vec<(i64, i64)> {
    NODES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// `soon`: foi a pessoa que mexeu na grelha, e os monitores já estavam assentes.
pub async fn apply(cells: Cells, between: Vec<(i64, i64)>, soon: bool) -> Result<()> {
    *NODES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = between;
    if cells.is_empty() {
        return Ok(());
    }
    let steady = if soon { Duration::from_millis(300) } else { STEADY };
    place::rearrange(steady, |names, rects, _| {
        // Com um monitor extra, a disposição foi feita quando ele entrou.
        let extended = names.iter().flatten().any(|name| name.starts_with(VIRTUAL));
        if extended { None } else { positions(rects, &wanted(names, &cells), &nodes()) }
    })
    .await
}

fn wanted(names: &[Vec<String>], cells: &Cells) -> Vec<Option<(i64, i64)>> {
    names.iter().map(|outputs| outputs.iter().find_map(|name| cells.get(name)).map(|cell| (cell.x, cell.y))).collect()
}

/// Os mesmos monitores com os físicos já nas posições da grelha; o virtual fica por colocar.
pub fn physical(names: &[Vec<String>], rects: &[Rect], cells: &Cells) -> Vec<Rect> {
    let mut placed = rects.to_vec();
    let real: Vec<usize> = (0..rects.len()).filter(|at| !names[*at].iter().any(|name| name.starts_with(VIRTUAL))).collect();
    let pick = |at: &usize| (names[*at].clone(), rects[*at]);
    let (own, sizes): (Vec<_>, Vec<_>) = real.iter().map(pick).unzip();
    for (at, (x, y)) in real.iter().zip(positions(&sizes, &wanted(&own, cells), &nodes()).unwrap_or_default()) {
        (placed[*at].0, placed[*at].1) = (x, y);
    }
    placed
}

/// Posição de um monitor de tamanho `own` encostado a `from`, na direção `(dx, dy)` da grelha.
pub fn next_to(from: Rect, own: (i32, i32), (dx, dy): (i64, i64)) -> (i32, i32) {
    let ((x, y, width, height), (own_w, own_h)) = (from, own);
    if dy == 0 || (dx != 0 && dx.abs() >= dy.abs()) {
        let shift = match dy.signum() {
            -1 => own_h.min(height) / 4 - own_h,
            1 => height - own_h.min(height) / 4,
            _ => 0,
        };
        (if dx < 0 { x - own_w } else { x + width }, y + shift)
    } else {
        let shift = match dx.signum() {
            -1 => own_w.min(width) / 4 - own_w,
            1 => width - own_w.min(width) / 4,
            _ => 0,
        };
        (x + shift, if dy < 0 { y - own_h } else { y + height })
    }
}

/// Com um nó entre os dois, os monitores não se podem encostar por esse lado: o GNOME recusa captar
/// uma borda entre monitores, e o rato saltava o nó. Ficam a tocar-se num só píxel, que é o menos
/// que ele aceita, desviados para baixo (ou para a direita, um por cima do outro).
fn apart(from: Rect, own: (i32, i32), (dx, dy): (i64, i64)) -> (i32, i32) {
    let (x, y, width, height) = from;
    if dy == 0 { (if dx < 0 { x - own.0 + 1 } else { x + width - 1 }, y + height) } else { (x + width, if dy < 0 { y - own.1 + 1 } else { y + height - 1 }) }
}

/// Cada monitor encosta ao vizinho mais perto na grelha. Em diagonal fica de lado, com um
/// quarto de altura em comum: o GNOME não aceita monitores que só se toquem no canto.
fn positions(rects: &[Rect], cells: &[Option<(i64, i64)>], nodes: &[(i64, i64)]) -> Option<Vec<(i32, i32)>> {
    let far = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() + (a.1 - b.1).abs();
    let mut order: Vec<(usize, (i64, i64))> = cells.iter().enumerate().filter_map(|(at, cell)| Some((at, (*cell)?))).collect();
    order.sort_by_key(|(_, cell)| (far(*cell, (0, 0)), *cell));
    let (&(anchor, origin), rest) = order.split_first()?;
    let mut spots: Vec<(i32, i32)> = rects.iter().map(|rect| (rect.0, rect.1)).collect();
    spots[anchor] = (0, 0);
    let mut placed = vec![(anchor, origin)];
    for &(index, cell) in rest {
        let &(near, from) = placed.iter().min_by_key(|(_, other)| far(cell, *other))?;
        let ((x, y), (_, _, width, height), (_, _, own_w, own_h)) = (spots[near], rects[near], rects[index]);
        let (dx, dy) = (cell.0 - from.0, cell.1 - from.1);
        let amid = |at: i64, a: i64, b: i64| at > a.min(b) && at < a.max(b);
        let split =
            nodes.iter().any(|node| dy == 0 && node.1 == cell.1 && amid(node.0, from.0, cell.0) || dx == 0 && node.0 == cell.0 && amid(node.1, from.1, cell.1));
        let beside = if split { apart } else { next_to };
        spots[index] = beside((x, y, width, height), (own_w, own_h), (dx, dy));
        placed.push((index, cell));
    }
    // Os que ninguém pôs na grelha ficam à direita de todos.
    let mut end = placed.iter().map(|(at, _)| spots[*at].0 + rects[*at].2).max()?;
    for at in (0..rects.len()).filter(|at| cells[*at].is_none()) {
        spots[at] = (end, 0);
        end += rects[at].2;
    }
    let (left, top) = (spots.iter().map(|spot| spot.0).min()?, spots.iter().map(|spot| spot.1).min()?);
    Some(spots.iter().map(|(x, y)| (x - left, y - top)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extra_monitor_does_not_undo_the_grid() {
        let names = [vec!["eDP-1".to_string()], vec!["HDMI-1".to_string()], vec!["Meta-0".to_string()]];
        let screens = [(0, 0, 1920, 1080), (1920, 0, 800, 600), (2720, 0, 640, 360)];
        let cells = serde_json::from_str(r#"{"eDP-1":{"x":0,"y":0},"HDMI-1":{"x":0,"y":-1}}"#).unwrap();
        assert_eq!(physical(&names, &screens, &cells), [(0, 600, 1920, 1080), (0, 0, 800, 600), (2720, 0, 640, 360)]);
        assert_eq!(physical(&names, &screens, &Cells::default()), screens);
    }

    #[test]
    fn follows_the_grid() {
        let screens = [(0, 0, 1920, 1080), (1920, 0, 800, 600)];
        assert_eq!(positions(&screens, &[Some((0, 0)), Some((-1, 0))], &[]), Some(vec![(800, 0), (0, 0)]));
        assert_eq!(positions(&screens, &[Some((0, 0)), Some((0, -1))], &[]), Some(vec![(0, 600), (0, 0)]));
        assert_eq!(positions(&screens, &[Some((0, 0)), Some((1, -1))], &[]), Some(vec![(0, 450), (1920, 0)]));
        assert_eq!(positions(&screens, &[None, None], &[]), None);
    }

    #[test]
    fn a_node_between_two_monitors_keeps_them_apart() {
        let screens = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
        let at = |cell, nodes: &[(i64, i64)]| positions(&screens, &[Some((0, 0)), Some(cell)], nodes).unwrap()[1];
        // este (0) | nó (1) | HDMI (2): nenhuma das duas bordas a captar encosta a outro monitor.
        assert_eq!(at((2, 0), &[(1, 0)]), (1919, 1080));
        assert_eq!(at((2, 0), &[]), (1920, 0), "só um buraco: ficam lado a lado");
        assert_eq!(at((2, 0), &[(3, 0), (1, 1)]), (1920, 0), "o nó não está no meio");
        assert_eq!(at((0, 2), &[(0, 1)]), (1920, 1079));
        assert_eq!(positions(&screens, &[Some((0, 0)), Some((-2, 0))], &[(-1, 0)]), Some(vec![(1919, 0), (0, 1080)]));
    }
}
