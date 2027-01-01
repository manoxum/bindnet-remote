//! A cerca: os monitores daqui em que pode andar o rato de quem entrou. Quem controla só se move pelo
//! que tem na grelha dele: o monitor em que entrou, ou todos menos os que aqui mostram outro nó.
use std::sync::{Mutex, MutexGuard};

use super::Area;
use crate::wire::frames::Side;

#[derive(Default)]
struct Fence {
    /// Vazia: pode andar por todo o lado.
    areas: Vec<Area>,
    /// O monitor principal: as posições absolutas são nele.
    #[cfg(any(target_os = "linux", test))]
    main: Option<Area>,
    /// Onde vai o rato, onde o sistema não o diz (GNOME). Sem se saber, não se trava: um engano
    /// prendia-o onde não há borda.
    #[cfg(any(target_os = "linux", test))]
    at: Option<(f64, f64)>,
}

fn inside(area: &Area, (x, y): (f64, f64)) -> (f64, f64) {
    (x.clamp(area.x, area.x + area.width - 1.0), y.clamp(area.y, area.y + area.height - 1.0))
}

impl Fence {
    fn holds(&self, (x, y): (f64, f64)) -> bool {
        self.areas.is_empty() || self.areas.iter().any(|area| area.holds(x, y))
    }

    /// O ponto permitido mais perto.
    fn nearest(&self, to: (f64, f64)) -> (f64, f64) {
        if self.holds(to) { to } else { nearest(&self.areas, to.0, to.1) }
    }

    /// Onde cai quem entra no conjunto (`whole`) por este lado: na borda do que pode usar.
    fn landing(&self, whole: Area, side: Side, at: f64) -> (f64, f64) {
        self.nearest(Area::around(self.areas.iter().copied()).unwrap_or(whole).inside(side, at))
    }

    /// Um movimento, encurtado ao que a cerca deixa. Fora de todos pára na borda do monitor em que
    /// está, como faz o sistema.
    #[cfg(any(target_os = "linux", test))]
    fn motion(&mut self, (dx, dy): (f64, f64)) -> (f64, f64) {
        if self.areas.is_empty() {
            self.at = None;
        }
        let Some(from) = self.at else { return (dx, dy) };
        let to = (from.0 + dx, from.1 + dy);
        let to = match self.areas.iter().find(|area| area.holds(from.0, from.1)) {
            Some(own) if !self.holds(to) => inside(own, to),
            _ => self.nearest(to),
        };
        self.at = Some(to);
        (to.0 - from.0, to.1 - from.1)
    }

    /// Uma posição de 0 a 1 no monitor principal, levada para dentro da cerca se lá couber.
    #[cfg(any(target_os = "linux", test))]
    fn point(&mut self, (x, y): (f64, f64)) -> (f64, f64) {
        let Some(main) = self.main.filter(|_| !self.areas.is_empty()) else {
            self.at = None;
            return (x, y);
        };
        let to = self.nearest((main.x + x * main.width, main.y + y * main.height));
        let to = inside(&main, to);
        self.at = Some(to);
        ((to.0 - main.x) / main.width, (to.1 - main.y) / main.height)
    }
}

static FENCE: Mutex<Option<Fence>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut Fence) -> T) -> T {
    let mut fence: MutexGuard<Option<Fence>> = FENCE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    work(fence.get_or_insert_default())
}

pub fn set(areas: Vec<Area>, _main: Option<Area>) {
    with(|fence| {
        fence.areas = areas;
        #[cfg(any(target_os = "linux", test))]
        (fence.main = _main);
    });
}

/// O rato foi mexido por quem cá está sentado: já não se sabe onde vai.
pub fn lost() {
    #[cfg(any(target_os = "linux", test))]
    with(|fence| fence.at = None);
}

/// O ponto mais perto, dentro de um destes.
pub fn nearest(areas: &[Area], x: f64, y: f64) -> (f64, f64) {
    let far = |(px, py): &(f64, f64)| (px - x).powi(2) + (py - y).powi(2);
    areas.iter().map(|area| inside(area, (x, y))).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((x, y))
}

/// Onde o rato fica, querendo ir para este ponto.
#[cfg(not(target_os = "linux"))]
pub fn hold(to: (f64, f64)) -> (f64, f64) {
    with(|fence| fence.nearest(to))
}

pub fn landing(whole: Area, side: Side, at: f64) -> (f64, f64) {
    with(|fence| fence.landing(whole, side, at))
}

/// O rato foi posto aqui.
#[cfg(target_os = "linux")]
pub fn entered(x: f64, y: f64) {
    with(|fence| fence.at = Some((x, y)));
}

#[cfg(target_os = "linux")]
pub fn motion(dx: f64, dy: f64) -> (f64, f64) {
    with(|fence| fence.motion((dx, dy)))
}

#[cfg(target_os = "linux")]
pub fn point(x: f64, y: f64) -> (f64, f64) {
    with(|fence| fence.point((x, y)))
}

#[cfg(test)]
#[path = "fence_tests.rs"]
mod tests;
