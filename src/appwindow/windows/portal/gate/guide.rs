//! Abrir as portas: as de um arrasto daqui e as de uma referência que o rato de
//! outro computador traz (a grelha dele diz quais são).
use std::sync::atomic::Ordering;

use super::{Gate, Phase, Show, cursor};
use crate::appwindow::doors::Door;
use crate::appwindow::log::note_as;
use crate::appwindow::windows::portal::FILE;
use crate::appwindow::windows::portal::paint::{Window, middle, outer};
use crate::appwindow::windows::window::screen_at;
use crate::dropzone::Catch;

pub(super) fn open(doors: &[Door], phase: fn() -> Phase, verb: &str) -> Vec<Gate> {
    let Some(screen) = screen_at(cursor()) else { return vec![] };
    let made = |Door { side, name, on }: &Door| {
        // Com monitor, foi a grelha que a pôs ali, mesmo que outro monitor esteja encostado.
        let middle = if on.is_some() { middle(screen, *side) } else { outer(screen, *side)? };
        // O destino regista-se antes de o círculo se ver.
        let files = matches!(phase(), Phase::Open) && FILE.load(Ordering::Relaxed);
        let catch = files.then(|| Catch::open(*side, screen)).flatten();
        Some(Gate { side: *side, window: Window::new(*side, middle, verb, name)?, phase: phase(), age: 0, hot: false, catch })
    };
    doors.iter().filter(|door| door.on.is_none_or(|on| on == screen)).filter_map(made).collect()
}

impl Show {
    /// Uma referência de outro computador: uma porta por cada lado para onde possa seguir. A do lado
    /// por onde acabou de chegar espera que a chegada termine.
    pub(super) fn guide(&mut self, doors: &[Door]) {
        let new: Vec<Door> = doors.iter().filter(|door| !self.gates.iter().any(|gate| gate.side == door.side)).cloned().collect();
        let found = if new.is_empty() { vec![] } else { open(&new, || Phase::Open, "Enviar para") };
        if !found.is_empty() {
            note_as("borda", &format!("porta mostrada (Enviar para): {} borda(s), referência de outro computador", found.len()));
        }
        self.gates.extend(found);
    }
}
