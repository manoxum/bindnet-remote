//! A janela arrastada até uma borda por onde atravessa como esqueleto. Com o arrasto de uma janela
//! o GNOME não tem barreiras nesses lados: é a extensão que diz que o ponteiro parou na borda.
use std::sync::Mutex;

use serde::Deserialize;

use super::{state, strip};
use crate::appwindow::detect::touching;
use crate::appwindow::log::note;
use crate::appwindow::system::{Moved, Skeleton};
use crate::input::edge::Area;
use crate::input::window_capture_allowed;
use crate::wire::frames::Side;

static SIDES: Mutex<Vec<Side>> = Mutex::new(vec![]);

#[derive(Deserialize)]
struct Push {
    e: String,
    id: u64,
    x: f64,
    y: f64,
    at: [f64; 4],
}

pub fn lifts(sides: impl IntoIterator<Item = Side>) {
    *SIDES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = sides.into_iter().collect();
}

/// `true`: era um aviso destes.
pub(super) fn heard(line: &str) -> bool {
    let Ok(Push { e, id, x, y, at: [left, top, width, height] }) = serde_json::from_str::<Push>(line) else { return false };
    if e != "push" {
        return false;
    }
    // Um visor não atravessa como esqueleto: larga-se na porta e muda-se o espelho.
    if viewer(id).is_some() {
        return true;
    }
    let sides = SIDES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let screen = Area { x: left, y: top, width, height };
    let moving = state().moving.filter(|(moved, _)| *moved == id);
    let side = touching((x, y), screen).find(|side| sides.contains(side) && crate::appwindow::doors::shown(screen, *side, (x, y)));
    let (Some((_, injected)), Some(side)) = (moving, side) else { return true };
    if !window_capture_allowed() {
        note("sem a autorização direta do GNOME não se capta a janela");
        return true;
    }
    crate::appwindow::doors::at(Some((x, y)));
    super::tell(Moved::Pushed { window: id as isize, side, injected });
    true
}

/// O centro aceitou: o arrasto deixa de ser o de uma janela, as barreiras voltam e o Escape cancela-o.
pub fn lift_cancel(window: isize) {
    state().moving.take_if(|(moved, _)| *moved == window as u64);
    state().dragging.send_replace(false);
    strip::escape();
}

/// Largada de volta em casa: a extensão leva a janela para onde está o ponteiro.
pub fn put(window: isize) {
    super::tell_shell(&format!(r#"{{"c":"put","id":{window}}}"#));
}

pub fn skeleton(window: isize) -> Option<Skeleton> {
    let state = state();
    let view = state.seen.get(&(window as u64))?;
    let part = |side: i32, whole: i32| (i64::from(side.max(0)) * 1000 / i64::from(whole.max(1))).clamp(1, 1000) as u16;
    let size = (part(view.frame[2], view.screen[2]), part(view.frame[3], view.screen[3]));
    Some(Skeleton { size, title: view.title.clone() })
}

pub fn icon(window: isize) -> Option<String> {
    state().seen.get(&(window as u64)).map(|view| view.icon.clone()).filter(|icon| !icon.is_empty())
}

/// Largado o esqueleto: pede-se a imagem da janela, e o resto é o de uma largada na borda.
pub fn fetch(window: isize) -> Option<Moved> {
    if !window_capture_allowed() {
        note("sem a autorização direta do GNOME não se capta a janela");
        return None;
    }
    tokio::spawn(super::events::capture(window as u64, vec![], false));
    None
}

/// O título, se a janela é um visor do Bindnet.
pub(super) fn viewer(id: u64) -> Option<String> {
    state().seen.get(&id).map(|view| view.title.clone()).filter(|title| crate::appwindow::protocol::is_viewer(title))
}

/// Longe das portas o arrasto é só do GNOME, a não ser que o monitor mostre um nó: sabe-o o centro.
pub(super) fn landed(id: u64, at: (f64, f64), injected: bool, still: bool) {
    crate::appwindow::doors::at(None);
    if viewer(id).is_none() && !still {
        super::tell(Moved::Landed { window: id as isize, at, injected });
    }
}
