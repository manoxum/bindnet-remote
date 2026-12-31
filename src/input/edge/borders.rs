//! As bordas dos ecrãs daqui por onde o rato sai, e as que não levam a lado nenhum.
use super::Area;
use crate::wire::frames::Side;

/// Os lados contam em todos os ecrãs, menos nos de `dead`: aí o rato não se capta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Borders {
    pub sides: Vec<Side>,
    pub dead: Vec<(Area, Side)>,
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

impl From<Vec<Side>> for Borders {
    fn from(sides: Vec<Side>) -> Borders {
        Borders { sides, dead: vec![] }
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
        let borders = Borders { sides: vec![Side::Right, Side::Bottom], dead: vec![(screen(0.0), Side::Bottom)] };
        assert_eq!(borders.at(99.0, 49.0).collect::<Vec<_>>(), [Side::Right]);
        assert_eq!(borders.at(100.0, 49.0).collect::<Vec<_>>(), [Side::Right, Side::Bottom]);
    }
}
