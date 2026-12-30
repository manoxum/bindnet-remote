//! Onde se põem as barreiras da captura: geometria partilhada pelos portais e pela via direta.
use super::super::super::Area;
use super::super::layout::Rect;
use super::super::layout::jumps::Jump;
use crate::input::edge::borders::Borders;
use crate::wire::frames::Side;

/// Para onde leva uma barreira: a um nó (borda de um ecrã) ou ao monitor extra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Node { zone: usize, side: Side },
    Jump(usize),
}

/// Extremos de uma barreira: x1, y1, x2, y2.
pub type Line = (i32, i32, i32, i32);

/// Uma zona como o sistema a diz (largura, altura, x, y), em retângulo (x, y, largura, altura).
pub fn region((width, height, x, y): (u32, u32, i32, i32)) -> Rect {
    (x, y, width as i32, height as i32)
}

/// O retângulo que envolve todas as zonas.
pub fn around(zones: &[Rect]) -> Option<Area> {
    Area::around(zones.iter().map(|&(x, y, w, h)| Area { x: x.into(), y: y.into(), width: w.into(), height: h.into() }))
}

/// Um salto de um monitor que já não está ali não se arma.
pub fn current<'a>(zones: &[Rect], jumps: impl Iterator<Item = &'a Jump>) -> Vec<Jump> {
    jumps.filter(|jump| zones.contains(&jump.from) && zones.contains(&jump.to)).copied().collect()
}

/// A linha da borda `side` de um ecrã, como o sistema a quer.
fn line((x, y, w, h): Rect, side: Side) -> Line {
    match side {
        Side::Left => (x, y, x, y + h - 1),
        Side::Right => (x + w, y, x + w, y + h - 1),
        Side::Top => (x, y, x + w - 1, y),
        Side::Bottom => (x, y + h, x + w - 1, y + h),
    }
}

/// A arrastar um ficheiro, a barreira de um nó fica do tamanho da porta.
pub fn gated(target: Target, line: Line) -> Line {
    match target {
        Target::Node { side, .. } if crate::appwindow::doors::file_drag() => crate::input::edge::door::clip(line, side),
        _ => line,
    }
}

/// Os saltos primeiro; numa borda com salto vale o salto.
pub fn barriers(zones: &[Rect], edges: &Borders, jumps: &[Jump]) -> Vec<(Target, Line)> {
    let mut found: Vec<_> = jumps.iter().enumerate().map(|(n, jump)| (Target::Jump(n), line(jump.from, jump.side))).collect();
    for (zone, &rect) in zones.iter().enumerate() {
        let middle = (f64::from(rect.0) + f64::from(rect.2) / 2.0, f64::from(rect.1) + f64::from(rect.3) / 2.0);
        for side in edges.at(middle.0, middle.1) {
            if !jumps.iter().any(|jump| jump.from == rect && jump.side == side) {
                found.push((Target::Node { zone, side }, line(rect, side)));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::super::layout::jumps;
    use super::*;

    #[test]
    fn a_zone_says_its_size_before_its_position() {
        let zones = [region((1920, 1080, 0, 0)), region((800, 600, 1920, -20))];
        assert_eq!(zones, [(0, 0, 1920, 1080), (1920, -20, 800, 600)]);
        assert_eq!(around(&zones), Some(Area { x: 0.0, y: -20.0, width: 2720.0, height: 1100.0 }));
        assert_eq!(around(&[]), None);
    }

    #[test]
    fn barriers_lie_on_the_wanted_borders() {
        let zones = [(0, 0, 100, 50), (100, 0, 100, 50)];
        let edges = Borders::from(vec![Side::Left, Side::Bottom]);
        let lines: Vec<_> = barriers(&zones[..1], &edges, &[]).into_iter().map(|(_, line)| line).collect();
        assert_eq!(lines, [(0, 0, 0, 49), (0, 50, 99, 50)]);
        let found = barriers(&zones, &Borders::from(vec![Side::Right, Side::Top]), &[]);
        assert_eq!(found[2], (Target::Node { zone: 1, side: Side::Right }, (200, 0, 200, 49)));
        assert_eq!(found[3], (Target::Node { zone: 1, side: Side::Top }, (100, 0, 199, 0)));
    }

    #[test]
    fn a_jump_takes_the_border_and_a_gone_monitor_has_none() {
        let real = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080), (3840, 0, 1920, 864)];
        let all = jumps::between(&real, &[(0, 0), (1920, 0), (1920, 1080)], 2);
        let armed = current(&real, all.iter());
        assert_eq!(armed.len(), all.len());
        assert!(current(&real[..2], all.iter()).is_empty());
        let found = barriers(&real, &Borders::from(vec![armed[0].side]), &armed);
        let on_its_border = |target: &Target| matches!(target, Target::Node { zone, side } if real[*zone] == armed[0].from && *side == armed[0].side);
        assert_eq!(found[0].0, Target::Jump(0));
        assert!(!found.iter().any(|(target, _)| on_its_border(target)));
    }
}
