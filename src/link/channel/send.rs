//! O que se entrega a um canal para enviar.
use std::sync::atomic::Ordering;

use super::Link;
use crate::link::direct::introduces;
use crate::wire::frames::{AUDIO, SPEAKER, UAC_VIEW};

impl Link {
    pub(in crate::link) fn restrain(&self, on: bool) {
        self.restrained.store(on, Ordering::Relaxed);
    }

    fn holds(&self, kind: u8) -> bool {
        self.restrained.load(Ordering::Relaxed) && !introduces(kind)
    }

    pub fn send(&self, kind: u8, data: Vec<u8>) {
        if self.holds(kind) {
            return;
        }
        self.health.used();
        match kind {
            UAC_VIEW => self.queue.view(kind, data),
            _ => self.queue.control(kind, data),
        }
    }

    /// `false` se o canal não está a acompanhar.
    pub fn send_media(&self, kind: u8, data: Vec<u8>, limit: usize) -> bool {
        if self.holds(kind) {
            return true;
        }
        self.health.used();
        if matches!(kind, AUDIO | SPEAKER) {
            self.health.played();
        }
        self.queue.media(kind, data, limit)
    }

    pub fn send_bulk(&self, kind: u8, data: Vec<u8>) {
        if self.holds(kind) {
            return;
        }
        self.health.used();
        self.queue.bulk(kind, data);
    }

    /// Leva som agora.
    pub fn playing(&self) -> bool {
        self.health.playing()
    }
}
