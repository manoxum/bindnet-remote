//! Quando é que o cursor está a empurrar uma borda que leva a outro nó.
use crate::input::edge::Area;
use crate::input::edge::borders::Borders;
pub use crate::input::edge::fence::nearest;
use crate::wire::frames::Side;

/// O sistema para o cursor um pouco antes do fim do ecrã.
const NEAR: f64 = 2.0;

fn inside(screens: &[Area], x: f64, y: f64) -> bool {
    screens.iter().any(|s| x >= s.x && x < s.x + s.width && y >= s.y && y < s.y + s.height)
}

/// A borda empurrada por um movimento (`dx`, `dy`) que deixou o cursor em (`x`, `y`), e o ponto do
/// ecrã donde se saiu. A passagem de um monitor para outro só é borda onde a grelha diz que o que
/// se segue é outra coisa; aí o sistema já pode ter posto o cursor do outro lado.
pub fn pushed(edges: &Borders, screens: &[Area], (x, y): (f64, f64), (dx, dy): (f64, f64)) -> Option<(Side, (f64, f64))> {
    let beyond = |side: &Side| match side {
        Side::Left => dx < 0.0 && !inside(screens, x - NEAR, y),
        Side::Right => dx > 0.0 && !inside(screens, x + NEAR, y),
        Side::Top => dy < 0.0 && !inside(screens, x, y - NEAR),
        Side::Bottom => dy > 0.0 && !inside(screens, x, y + NEAR),
    };
    if let Some(side) = edges.at(x, y).find(beyond) {
        return Some((side, (x, y)));
    }
    let (fx, fy) = (x - dx, y - dy);
    let from = screens.iter().find(|screen| screen.holds(fx, fy))?;
    let onto = |side: &Side| match side {
        Side::Left => dx < 0.0 && x - NEAR < from.x,
        Side::Right => dx > 0.0 && x + NEAR >= from.x + from.width,
        Side::Top => dy < 0.0 && y - NEAR < from.y,
        Side::Bottom => dy > 0.0 && y + NEAR >= from.y + from.height,
    };
    edges.through(fx, fy).find(onto).map(|side| (side, nearest(std::slice::from_ref(from), x, y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS: [Area; 2] = [Area { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 }, Area { x: 1440.0, y: -180.0, width: 1920.0, height: 1080.0 }];

    #[test]
    fn only_the_outside_counts() {
        let pushed = |edges: &Borders, screens: &[Area], at, by| pushed(edges, screens, at, by).map(|(side, _)| side);
        let all = Borders::from(vec![Side::Left, Side::Right, Side::Top, Side::Bottom]);
        assert_eq!(pushed(&all, &SCREENS, (1439.9, 400.0), (5.0, 0.0)), None, "aqui começa o outro monitor");
        assert_eq!(pushed(&all, &SCREENS, (3359.9, 400.0), (5.0, 0.0)), Some(Side::Right));
        assert_eq!(pushed(&all, &SCREENS, (3359.9, 400.0), (-5.0, 0.0)), None);
        assert_eq!(pushed(&all, &SCREENS, (700.0, 0.0), (0.0, -3.0)), Some(Side::Top));
        assert_eq!(pushed(&vec![Side::Left].into(), &SCREENS, (700.0, 0.0), (0.0, -3.0)), None, "esta borda não leva a lado nenhum");
        assert_eq!(pushed(&all, &SCREENS, (700.0, 400.0), (900.0, 0.0)), None);
        // Na grelha há um nó entre os dois monitores.
        let between = Borders { through: vec![(SCREENS[0], Side::Right)], ..all };
        assert_eq!(pushed(&between, &SCREENS, (1439.9, 400.0), (5.0, 0.0)), Some(Side::Right));
        assert_eq!(pushed(&between, &SCREENS, (1460.0, 400.0), (40.0, 0.0)), Some(Side::Right), "depressa: o cursor já passou");
        assert_eq!(pushed(&between, &SCREENS, (1460.0, 400.0), (5.0, 0.0)), None);
        assert_eq!(super::pushed(&between, &SCREENS, (1460.0, 400.0), (40.0, 0.0)).map(|found| found.1), Some((1439.0, 400.0)));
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
