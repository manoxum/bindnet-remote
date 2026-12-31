//! Os lados com quem receba, as faixas abertas por empurrão, e o que o gancho do rato pergunta.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use super::door;
use crate::appwindow::system::Moved;
use crate::dropzone::QUIET;
use crate::dropzone::screen::{button_down, primary_down, unused};
use crate::input::edge::door::life;
use crate::wire::frames::Side;

/// Um bit por lado. `STRIPS` é da própria faixa: marca ao abrir e desmarca ao fechar.
static AIMED: AtomicU8 = AtomicU8::new(0);
static STRIPS: AtomicU8 = AtomicU8::new(0);
static CARRYING: AtomicBool = AtomicBool::new(false);
/// Quando se perguntou pela última vez, e por que lado: o gancho corre a cada movimento.
static ASKED: Mutex<Option<(Side, Instant)>> = Mutex::new(None);
const AGAIN: Duration = Duration::from_millis(500);

pub struct Open(u8);

impl Open {
    pub fn new(side: Side) -> Open {
        STRIPS.fetch_or(1 << side as u8, Ordering::Relaxed);
        Open(1 << side as u8)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        STRIPS.fetch_and(!self.0, Ordering::Relaxed);
    }
}

pub fn aim(sides: impl IntoIterator<Item = Side>) {
    AIMED.store(sides.into_iter().fold(0, |all, side| all | 1 << side as u8), Ordering::Relaxed);
}

/// Só com um arrasto a atravessar: o resto vê-o o gancho do rato (`holds`).
pub fn ask(side: Side) {
    if is_carrying() && primary_down() {
        crate::appwindow::windows::tell(Moved::Held(side));
    }
}

pub fn carrying(on: bool) {
    CARRYING.store(on, Ordering::Relaxed);
}

pub fn is_carrying() -> bool {
    CARRYING.load(Ordering::Relaxed)
}

/// O centro recusou: aqui não há nada marcado para desfazer, e a zona da porta não é dele.
pub fn dismiss() {}

/// Chamado pelo gancho do rato só quando se empurra uma borda: `true`, o rato não sai por ela.
pub fn holds(side: Side) -> bool {
    let quiet = unused().is_some_and(|at| at.elapsed() < QUIET);
    let (strips, aimed) = (STRIPS.load(Ordering::Relaxed), AIMED.load(Ordering::Relaxed));
    let (held, ask) = life::holds(door::is_open(side), strips, aimed, 1 << side as u8, is_carrying(), quiet, button_down());
    if ask {
        let mut last = ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if last.is_none_or(|(at, when)| at != side || when.elapsed() >= AGAIN) {
            *last = Some((side, Instant::now()));
            crate::appwindow::windows::tell(Moved::Held(side));
        }
    }
    held
}

pub fn can_carry() -> bool {
    true
}
