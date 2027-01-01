//! A cerca: os monitores daqui em que pode andar o rato de quem entrou. Quem controla só se move pelo
//! que tem na grelha dele: o monitor em que entrou, ou todos menos os que aqui mostram outro nó.
use std::sync::{Mutex, MutexGuard};

use super::Area;

/// Vazia: pode andar por todo o lado.
static OPEN: Mutex<Vec<Area>> = Mutex::new(vec![]);
/// Onde vai o rato, onde o sistema não o diz (GNOME).
#[cfg(any(target_os = "linux", test))]
static AT: Mutex<(f64, f64)> = Mutex::new((0.0, 0.0));

fn open() -> MutexGuard<'static, Vec<Area>> {
    OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn set(areas: Vec<Area>) {
    *open() = areas;
}

/// O ponto permitido mais perto.
pub fn nearest(areas: &[Area], x: f64, y: f64) -> (f64, f64) {
    if areas.iter().any(|area| area.holds(x, y)) {
        return (x, y);
    }
    let held = |s: &Area| (x.clamp(s.x, s.x + s.width - 1.0), y.clamp(s.y, s.y + s.height - 1.0));
    let far = |(px, py): &(f64, f64)| (px - x).powi(2) + (py - y).powi(2);
    areas.iter().map(held).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((x, y))
}

/// Onde o rato fica, querendo ir para este ponto.
#[cfg(not(target_os = "linux"))]
pub fn hold((x, y): (f64, f64)) -> (f64, f64) {
    nearest(&open(), x, y)
}

/// Entrou em (`x`, `y`): o que falta andar para ficar dentro da cerca.
#[cfg(any(target_os = "linux", test))]
pub fn entered(x: f64, y: f64) -> (f64, f64) {
    let to = nearest(&open(), x, y);
    *AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = to;
    (to.0 - x, to.1 - y)
}

/// Um movimento, encurtado ao que a cerca deixa.
#[cfg(any(target_os = "linux", test))]
pub fn motion(dx: f64, dy: f64) -> (f64, f64) {
    let areas = open();
    if areas.is_empty() {
        return (dx, dy);
    }
    let mut at = AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (from, to) = (*at, nearest(&areas, at.0 + dx, at.1 + dy));
    *at = to;
    (to.0 - from.0, to.1 - from.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_stays_on_the_screens_it_may_use() {
        let screen = |x| Area { x, y: 0.0, width: 100.0, height: 50.0 };
        assert_eq!(motion(500.0, 0.0), (500.0, 0.0), "sem cerca");
        set(vec![screen(0.0)]);
        // Entrou pela direita do conjunto, onde está um monitor que mostra outro nó.
        assert_eq!(entered(197.0, 10.0), (-98.0, 0.0));
        assert_eq!(motion(30.0, 5.0), (0.0, 5.0));
        assert_eq!(motion(-10.0, 0.0), (-10.0, 0.0));
        set(vec![screen(0.0), screen(100.0)]);
        assert_eq!(motion(60.0, 0.0), (60.0, 0.0), "de um permitido para outro");
        set(vec![]);
    }
}
