//! O regresso do que se levava: a porta diz isso, na chegada e enquanto o botão não subir.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::appwindow::doors::Door;

/// A próxima chegada é um regresso; e até o botão subir as portas são de volta.
pub(super) static RETURNING: AtomicBool = AtomicBool::new(false);
pub(super) static BACK: AtomicBool = AtomicBool::new(false);

/// As portas de uma referência que o rato de outro computador traz: aqui não há botão premido.
static WAYS: Mutex<Vec<Door>> = Mutex::new(vec![]);

pub(super) fn guided() -> MutexGuard<'static, Vec<Door>> {
    WAYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn ways(doors: Vec<Door>) {
    if doors.is_empty() && guided().is_empty() {
        return;
    }
    let ended = doors.is_empty();
    *guided() = doors;
    // Se saiu pela porta, ela engole-o; se se largou noutro sítio, só se fecha.
    super::THREAD.get_or_init(super::start);
    super::post(if ended { super::SWALLOW } else { super::BEGIN });
}

pub fn returning() {
    RETURNING.store(true, Ordering::Relaxed);
    BACK.store(true, Ordering::Relaxed);
}

/// O arrasto daqui recomeçou depois de ter ido e voltado.
pub fn resumed() {
    returning();
    arrive();
}

pub fn arrive() {
    super::post(super::ARRIVE);
}
