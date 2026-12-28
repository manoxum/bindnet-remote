//! Há quanto tempo um canal serve para alguma coisa, e com que pressa se mede por isso.
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::{Instant, sleep};

use super::rhythm::{BUSY, PARKED, PING_BUSY, YOUNG};
use super::{Health, trial};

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

    fn pause(&self) -> Duration {
        if self.trying() {
            return trial::STEP;
        }
        if self.parked.load(Ordering::Relaxed) {
            return PARKED.rest;
        }
        let young = !self.services() && self.spread().is_some_and(|spread| spread.samples < YOUNG);
        if young || self.in_use() { PING_BUSY } else { self.rhythm.rest }
    }

    /// Espera até à próxima medida; se o canal passar a ser usado a meio, aperta logo.
    pub async fn rest(&self) {
        let asked = Instant::now();
        while asked.elapsed() < self.pause() {
            sleep(PING_BUSY.min(self.pause())).await;
        }
    }
}
