//! Quando é que o cursor está a empurrar uma borda que leva a outro nó.
use crate::input::edge::Area;
use crate::input::edge::borders::Borders;
use crate::wire::frames::Side;

/// O sistema para o cursor um pouco antes do fim do ecrã.
const NEAR: f64 = 2.0;

fn inside(screens: &[Area], x: f64, y: f64) -> bool {
    screens.iter().any(|s| x >= s.x && x < s.x + s.width && y >= s.y && y < s.y + s.height)
}

/// A borda empurrada por um movimento (`dx`, `dy`) com o cursor já parado em (`x`, `y`).
/// A passagem de um monitor para outro não é borda.
pub fn pushed(edges: &Borders, screens: &[Area], (x, y): (f64, f64), (dx, dy): (f64, f64)) -> Option<Side> {
    let beyond = |side: &Side| match side {
        Side::Left => dx < 0.0 && !inside(screens, x - NEAR, y),
        Side::Right => dx > 0.0 && !inside(screens, x + NEAR, y),
        Side::Top => dy < 0.0 && !inside(screens, x, y - NEAR),
        Side::Bottom => dy > 0.0 && !inside(screens, x, y + NEAR),
    };
    edges.at(x, y).find(beyond)
}

/// O ponto permitido mais perto: o cursor nunca fica fora dos ecrãs.
pub fn nearest(screens: &[Area], x: f64, y: f64) -> (f64, f64) {
    if inside(screens, x, y) {
        return (x, y);
    }
    let held = |s: &Area| (x.clamp(s.x, s.x + s.width - 1.0), y.clamp(s.y, s.y + s.height - 1.0));
    let far = |(px, py): &(f64, f64)| (px - x).powi(2) + (py - y).powi(2);
    screens.iter().map(held).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS: [Area; 2] = [Area { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 }, Area { x: 1440.0, y: -180.0, width: 1920.0, height: 1080.0 }];

    #[test]
    fn only_the_outside_counts() {
        let all = Borders::from(vec![Side::Left, Side::Right, Side::Top, Side::Bottom]);
        assert_eq!(pushed(&all, &SCREENS, (1439.9, 400.0), (5.0, 0.0)), None, "aqui começa o outro monitor");
        assert_eq!(pushed(&all, &SCREENS, (3359.9, 400.0), (5.0, 0.0)), Some(Side::Right));
        assert_eq!(pushed(&all, &SCREENS, (3359.9, 400.0), (-5.0, 0.0)), None);
        assert_eq!(pushed(&all, &SCREENS, (700.0, 0.0), (0.0, -3.0)), Some(Side::Top));
        assert_eq!(pushed(&vec![Side::Left].into(), &SCREENS, (700.0, 0.0), (0.0, -3.0)), None, "esta borda não leva a lado nenhum");
        assert_eq!(pushed(&all, &SCREENS, (700.0, 400.0), (900.0, 0.0)), None);
    }

    #[test]
    fn the_pointer_stays_on_a_screen() {
        assert_eq!(nearest(&SCREENS, 1500.0, 100.0), (1500.0, 100.0));
        assert_eq!(nearest(&SCREENS, -40.0, 100.0), (0.0, 100.0));
        // Por cima do primeiro monitor não há ecrã, mesmo estando dentro do conjunto.
        assert_eq!(nearest(&SCREENS, 100.0, -100.0), (100.0, 0.0));
        assert_eq!(nearest(&[], 7.0, 8.0), (7.0, 8.0));
    }
}
