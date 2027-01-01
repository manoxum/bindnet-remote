//! As bordas dos ecrãs daqui por onde o rato sai, e as que não levam a lado nenhum.
use super::Area;
use crate::wire::frames::Side;

/// Os lados contam em todos os ecrãs, menos nos de `dead`: aí o rato não se capta. Em `through` há
/// outro ecrã daqui encostado, mas a grelha diz que se sai por aí.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Borders {
    pub sides: Vec<Side>,
    pub dead: Vec<(Area, Side)>,
    pub through: Vec<(Area, Side)>,
}

impl Borders {
    pub fn is_empty(&self) -> bool {
        self.sides.is_empty()
    }

    /// Os lados que contam no ecrã onde está o ponto.
    pub fn at(&self, x: f64, y: f64) -> impl Iterator<Item = Side> {
        self.sides.iter().copied().filter(move |side| !self.dead.iter().any(|(area, dead)| dead == side && area.holds(x, y)))
    }
}

impl Borders {
    /// Os lados por onde, no ecrã onde está o ponto, se sai mesmo havendo outro ecrã encostado.
    #[cfg(any(not(target_os = "linux"), test))]
    pub fn through(&self, x: f64, y: f64) -> impl Iterator<Item = Side> {
        self.through.iter().filter(move |(area, _)| area.holds(x, y)).map(|(_, side)| *side)
    }
}

impl Area {
    /// `other` encosta a este ecrã do lado `side`.
    pub fn touches(&self, other: &Area, side: Side) -> bool {
        let across = self.x < other.x + other.width && other.x < self.x + self.width;
        let along = self.y < other.y + other.height && other.y < self.y + self.height;
        match side {
            Side::Left => along && other.x + other.width == self.x,
            Side::Right => along && self.x + self.width == other.x,
            Side::Top => across && other.y + other.height == self.y,
            Side::Bottom => across && self.y + self.height == other.y,
        }
    }
}

impl From<Vec<Side>> for Borders {
    fn from(sides: Vec<Side>) -> Borders {
        Borders { sides, ..Borders::default() }
    }
}

impl super::Visit {
    /// Quanto o movimento se dirige à porta por onde se entrou (negativo: afasta-se).
    pub fn toward(&self, dx: f64, dy: f64) -> f64 {
        match self.door {
            Side::Left => -dx,
            Side::Right => dx,
            Side::Top => -dy,
            Side::Bottom => dy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_border_counts_only_on_its_screen() {
        let screen = |x| Area { x, y: 0.0, width: 100.0, height: 50.0 };
        let borders = Borders { sides: vec![Side::Right, Side::Bottom], dead: vec![(screen(0.0), Side::Bottom)], through: vec![(screen(0.0), Side::Right)] };
        assert_eq!(borders.at(99.0, 49.0).collect::<Vec<_>>(), [Side::Right]);
        assert_eq!(borders.at(100.0, 49.0).collect::<Vec<_>>(), [Side::Right, Side::Bottom]);
        assert_eq!((borders.through(99.0, 10.0).count(), borders.through(150.0, 10.0).count()), (1, 0));
    }

    #[test]
    fn screens_that_share_a_border_touch_only_by_it() {
        let (a, b) = (Area { x: 0.0, y: 0.0, width: 100.0, height: 50.0 }, Area { x: 100.0, y: 20.0, width: 100.0, height: 50.0 });
        let touching = [Side::Left, Side::Right, Side::Top, Side::Bottom].map(|side| a.touches(&b, side));
        assert_eq!(touching, [false, true, false, false]);
        assert!(b.touches(&a, Side::Left) && !a.touches(&Area { y: 50.0, ..b }, Side::Right));
    }
}
