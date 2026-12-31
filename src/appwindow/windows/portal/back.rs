//! O regresso do que se levava: a porta diz isso, na chegada e enquanto o botão não subir.
use std::sync::atomic::{AtomicBool, Ordering};

/// A próxima chegada é um regresso; e até o botão subir as portas são de volta.
pub(super) static RETURNING: AtomicBool = AtomicBool::new(false);
pub(super) static BACK: AtomicBool = AtomicBool::new(false);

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
