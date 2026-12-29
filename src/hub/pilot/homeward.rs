//! O caminho para casa: os monitores daqui e o arrasto que de um nó se empurrou para cá.
use std::time::Duration;

use tokio::time::Instant;

use super::Pilot;
use crate::input::edge::Area;
use crate::input::grid::{Cell, HOME};
use crate::input::keys;

/// Entre empurrar a borda e o nó devolver o arrasto.
const SHOVE: Duration = Duration::from_secs(3);

impl Pilot {
    /// O botão principal que este utilizador tem premido no nó.
    pub(super) fn holds_primary(&self) -> bool {
        self.held.contains(&[keys::LEFT_BUTTON, keys::LEFT_BUTTON + 1])
    }

    pub(super) fn note_shove(&mut self, home: bool) {
        if home {
            self.shoved = Some(Instant::now());
        }
    }

    /// Com o botão premido, este utilizador acabou de empurrar o nó para casa.
    pub fn drags_home(&self) -> bool {
        self.away.is_some() && self.holds_primary() && self.shoved.is_some_and(|at| at.elapsed() < SHOVE)
    }

    /// O monitor daqui onde está o ponto (ou o mais perto dele).
    pub(super) fn screen_at(&self, x: f64, y: f64) -> (Cell, Area) {
        let away = |area: &Area| (area.x - x).max(x - area.x - area.width).max(0.0) + (area.y - y).max(y - area.y - area.height).max(0.0);
        let screens = self.screens();
        screens.into_iter().min_by(|a, b| away(&a.1).total_cmp(&away(&b.1))).unwrap_or((HOME, Area { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }))
    }
}
