//! Quando se abre uma faixa: os lados com quem receba, a que está aberta, e o que o gancho pergunta.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use super::door;
use crate::appwindow::system::Moved;
use crate::dropzone::QUIET;
use crate::dropzone::screen::{button_down, primary_down, unused};
use crate::wire::frames::Side;

/// Lados com quem receba, e o lado da faixa aberta: um bit por lado.
pub(super) static AIMED: AtomicU8 = AtomicU8::new(0);
pub(super) static SHOWN: AtomicU8 = AtomicU8::new(0);
pub(super) static CARRYING: AtomicBool = AtomicBool::new(false);

pub fn aim(sides: impl IntoIterator<Item = Side>) {
    AIMED.store(sides.into_iter().fold(0, |all, side| all | 1 << side as u8), Ordering::Relaxed);
}

/// Só com um arrasto a atravessar: o resto vê-o o gancho do rato (`holds`).
pub fn ask(side: Side) {
    if CARRYING.load(Ordering::Relaxed) && primary_down() {
        crate::appwindow::windows::tell(Moved::Held(side));
    }
}

pub fn carrying(on: bool) {
    CARRYING.store(on, Ordering::Relaxed);
}

pub fn dismiss() {
    SHOWN.store(0, Ordering::Relaxed);
}

/// Chamado pelo gancho do rato só quando se empurra uma borda: `true`, o rato não sai por ela.
pub fn holds(side: Side) -> bool {
    if CARRYING.load(Ordering::Relaxed) || unused().is_some_and(|at| at.elapsed() < QUIET) {
        return false;
    }
    let bit = 1 << side as u8;
    if let Some(held) = crate::input::edge::door::strip_holds(SHOWN.load(Ordering::Relaxed), bit, button_down()) {
        return held;
    }
    SHOWN.store(0, Ordering::Relaxed);
    if AIMED.load(Ordering::Relaxed) & bit == 0 || !button_down() {
        return false;
    }
    door::forget();
    SHOWN.store(bit, Ordering::Relaxed);
    crate::appwindow::windows::tell(Moved::Held(side));
    true
}

pub fn can_carry() -> bool {
    true
}
