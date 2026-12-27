//! Há quanto tempo um canal serve para alguma coisa.
use std::sync::atomic::{AtomicU64, Ordering};

use super::Health;
use super::rhythm::BUSY;

impl Health {
    pub(super) fn now(&self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }

    fn recent(&self, at: &AtomicU64) -> bool {
        let at = at.load(Ordering::Relaxed);
        at > 0 && self.now().saturating_sub(at) < BUSY.as_micros() as u64
    }

    pub(super) fn in_use(&self) -> bool {
        self.recent(&self.used)
    }

    /// Leva som agora.
    pub fn playing(&self) -> bool {
        self.recent(&self.played)
    }

    pub fn played(&self) {
        self.played.store(self.now().max(1), Ordering::Relaxed);
    }

    pub fn used(&self) {
        self.used.store(self.now().max(1), Ordering::Relaxed);
    }
}
