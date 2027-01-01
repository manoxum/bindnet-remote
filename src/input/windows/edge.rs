//! Se o rato empurrou uma borda por onde pode sair, e o que se regista quando não sai.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use super::monitors;
use crate::input::Input;
use crate::input::edge::borders::Borders;
use crate::wire::frames::Side;

/// O mesmo aviso não se repete enquanto se continua a empurrar.
const AGAIN: Duration = Duration::from_secs(30);

static NOTED: Mutex<Option<(&str, Instant)>> = Mutex::new(None);

/// A borda empurrada no monitor onde está o cursor, e o cursor. O ponto vem por cortar: fora de todos os
/// monitores é um empurrão, e a passagem de um para outro só é borda onde a grelha diz que o que se
/// segue é outra coisa.
pub(super) fn pushed(edges: &Borders, to: POINT) -> Option<(Side, f64, f64)> {
    let there = unsafe { MonitorFromPoint(to, MONITOR_DEFAULTTONULL) };
    let onto = !there.is_null();
    if onto && edges.through.is_empty() {
        return None;
    }
    let mut at = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut at) };
    // Corre a cada movimento, dentro do gancho: dentro do mesmo monitor acaba aqui.
    if onto && there == unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONULL) } {
        return None;
    }
    let (x, y) = (f64::from(at.x), f64::from(at.y));
    let screen = monitors::list().iter().map(monitors::area).find(|screen| screen.holds(x, y))?;
    let crossed: Vec<Side> = screen.beyond(to.x.into(), to.y.into()).collect();
    let found = if onto { edges.through(x, y).find(|side| crossed.contains(side)) } else { edges.at(x, y).find(|side| crossed.contains(side)) };
    found.map(|side| (side, x, y))
}

/// Só envia: escrever dentro do gancho podia atrasá-lo, e o Windows retira um gancho lento.
pub(super) fn note(inputs: &UnboundedSender<Input>, why: &'static str) {
    let mut last = NOTED.lock().unwrap();
    if last.is_some_and(|(before, at)| before == why && at.elapsed() < AGAIN) {
        return;
    }
    *last = Some((why, Instant::now()));
    let _ = inputs.send(Input::Note(why));
}

/// Com um botão premido (seleção, barra) o que se leva continua no monitor encostado.
pub(super) fn carries_on(to: POINT) -> bool {
    crate::appwindow::windows::buttons::any_down() && !unsafe { MonitorFromPoint(to, MONITOR_DEFAULTTONULL) }.is_null()
}
