//! O que se diz à extensão do GNOME sobre as portas, e o que ela conta.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use tokio::sync::mpsc::UnboundedSender;

use super::Door;
use crate::input::edge::{Area, door};
use crate::wire::frames::Side;

static ORDER: Mutex<String> = Mutex::new(String::new());
/// A extensão ligada desenha portas: a de uma sessão antiga não, e aí a borda toda passa, como antes.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Há um arrasto de ficheiros em curso, visto pelo ícone que o segue.
static FILE: AtomicBool = AtomicBool::new(false);

#[cfg_attr(test, allow(dead_code))]
pub(super) fn tell(doors: &[Door]) {
    let order = order(doors);
    let mut last = ORDER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *last != order {
        crate::appwindow::linux::tell_shell(&order);
        *last = order;
    }
}

/// `on` é o monitor da porta (x, y, largura, altura); uma extensão antiga ignora-o.
fn order(doors: &[Door]) -> String {
    let on = |door: &Door| door.on.map(|area| [area.x, area.y, area.width, area.height].map(|value| value as i64));
    let doors: Vec<_> = doors.iter().map(|door| serde_json::json!({"side": door.side.name(), "name": door.name, "on": on(door)})).collect();
    serde_json::json!({"c": "doors", "long": door::LONG, "doors": doors}).to_string()
}

/// A extensão que se liga fica a par.
pub fn greet(shell: &UnboundedSender<String>) {
    let order = ORDER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    if !order.is_empty() {
        let _ = shell.send(order);
    }
}

pub fn gone() {
    SHOWN.store(false, Ordering::Relaxed);
    drag(false);
}

#[derive(Deserialize)]
#[serde(tag = "e", rename_all = "lowercase")]
enum Heard {
    Doors,
    Drag { on: bool },
}

/// `true`: era um aviso destes.
pub fn heard(line: &str) -> bool {
    match serde_json::from_str(line) {
        Ok(Heard::Doors) => SHOWN.store(true, Ordering::Relaxed),
        Ok(Heard::Drag { on }) => drag(on),
        Err(_) => return false,
    }
    true
}

fn drag(on: bool) {
    if FILE.swap(on, Ordering::Relaxed) != on {
        // As barreiras mudam de tamanho.
        crate::appwindow::linux::rearm();
    }
}

pub fn file_drag() -> bool {
    FILE.load(Ordering::Relaxed)
}

/// Uma janela levada a este ponto passa por este lado?
pub fn shown(screen: Area, side: Side, (x, y): (f64, f64)) -> bool {
    !SHOWN.load(Ordering::Relaxed) || door::within(screen, side, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_names_each_neighbour_and_without_the_new_extension_any_point_passes() {
        let screen = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
        let order = order(&[Door { side: Side::Right, name: "Sala \"A\"".into(), on: Some(screen) }]);
        assert!(order.contains(r#""c":"doors""#) && order.contains(r#""side":"right""#) && order.contains(r#"Sala \"A\""#), "{order}");
        assert!(order.contains(r#""on":[0,0,1920,1080]"#), "{order}");
        assert!(shown(screen, Side::Right, (1919.0, 10.0)), "extensão antiga: como antes");
    }
}
