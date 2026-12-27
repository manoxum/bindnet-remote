//! Quando o monitor extra não pôde ser posto no lugar da grelha, o ponteiro salta para lá a
//! partir da borda certa, e volta pela oposta. Não muda os ecrãs: só se move o cursor.
use std::collections::BTreeMap;
use std::sync::LazyLock;

use tokio::sync::watch;

use super::place::Rect;
use crate::wire::frames::Side;

/// Fica dentro do ecrã de chegada, sem encostar à borda de onde voltaria.
const INSIDE: i32 = 3;

/// De uma borda de `from` para a borda oposta de `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    pub side: Side,
    pub from: Rect,
    pub to: Rect,
    /// O que se soma à coordenada ao longo da borda para ficar alinhado como na grelha.
    offset: i32,
}

impl Jump {
    pub fn arrival(&self, x: f64, y: f64) -> (f64, f64) {
        let (left, top, width, height) = self.to;
        let along = |at: f64, start: i32, size: i32| (at + f64::from(self.offset)).clamp(f64::from(start + 1), f64::from(start + size - 2));
        match self.side {
            Side::Bottom => (along(x, left, width), f64::from(top + INSIDE)),
            Side::Top => (along(x, left, width), f64::from(top + height - INSIDE)),
            Side::Right => (f64::from(left + INSIDE), along(y, top, height)),
            Side::Left => (f64::from(left + width - INSIDE), along(y, top, height)),
        }
    }
}

/// Se `b` encosta ao lado `side` de `a`.
fn touches(a: Rect, b: Rect, side: Side) -> bool {
    let across = a.0 < b.0 + b.2 && b.0 < a.0 + a.2;
    let along = a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
    match side {
        Side::Top => across && b.1 + b.3 == a.1,
        Side::Bottom => across && a.1 + a.3 == b.1,
        Side::Left => along && b.0 + b.2 == a.0,
        Side::Right => along && a.0 + a.2 == b.0,
    }
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}

/// `real` é onde os monitores estão; `spots`, onde a grelha os quer; `ours`, o monitor extra.
pub fn between(real: &[Rect], spots: &[(i32, i32)], ours: usize) -> Vec<Jump> {
    let wanted: Vec<Rect> = real.iter().zip(spots).map(|(rect, spot)| (spot.0, spot.1, rect.2, rect.3)).collect();
    // Só há barreiras nas bordas que não dão para outro monitor.
    let outer = |at: usize, side| !real.iter().any(|other| touches(real[at], *other, side));
    let mut found = vec![];
    for at in (0..real.len()).filter(|at| *at != ours) {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            if !touches(wanted[at], wanted[ours], side) || touches(real[at], real[ours], side) {
                continue;
            }
            let shift = |index: usize| {
                let (dx, dy) = (wanted[index].0 - real[index].0, wanted[index].1 - real[index].1);
                if side.vertical() { dy } else { dx }
            };
            let offset = shift(at) - shift(ours);
            if outer(at, side) {
                found.push(Jump { side, from: real[at], to: real[ours], offset });
            }
            if outer(ours, opposite(side)) {
                found.push(Jump { side: opposite(side), from: real[ours], to: real[at], offset: -offset });
            }
        }
    }
    found
}

/// Os saltos de cada monitor extra, por nome.
static NOW: LazyLock<watch::Sender<BTreeMap<String, Vec<Jump>>>> = LazyLock::new(Default::default);

pub fn watch() -> watch::Receiver<BTreeMap<String, Vec<Jump>>> {
    NOW.subscribe()
}

pub fn publish(name: &str, jumps: Vec<Jump>) {
    NOW.send_if_modified(|all| {
        if jumps.is_empty() {
            return all.remove(name).is_some();
        }
        all.insert(name.to_string(), jumps.clone()) != Some(jumps)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enters_from_the_grid_edge_when_the_monitor_stayed_on_the_right() {
        // O telefone está por baixo do HDMI-1 na grelha, mas o GNOME deixou-o à direita.
        let real = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080), (3840, 0, 1920, 864)];
        let jumps = between(&real, &[(0, 0), (1920, 0), (1920, 1080)], 2);
        assert_eq!(jumps.len(), 2);
        assert_eq!((jumps[0].side, jumps[0].from), (Side::Bottom, real[1]));
        assert_eq!(jumps[0].arrival(2880.0, 1080.0), (4800.0, 3.0));
        assert_eq!((jumps[1].side, jumps[1].from), (Side::Top, real[2]));
        assert_eq!(jumps[1].arrival(4800.0, 0.0), (2880.0, 1077.0));
    }

    #[test]
    fn nothing_to_do_when_it_is_already_in_place() {
        let real = [(0, 0, 1920, 1080), (0, 1080, 1920, 864)];
        assert!(between(&real, &[(0, 0), (0, 1080)], 1).is_empty());
    }
}
