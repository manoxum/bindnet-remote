//! O que se sabe do outro lado de um canal, e o que isso permite.
use std::sync::atomic::Ordering;

use super::Link;
use crate::wire::messages::Abilities;
use crate::wire::pacts::Pact;

impl Link {
    /// Chegou a apresentação do outro lado.
    pub fn introduced(&self, hello: &[u8], pact: &Pact) {
        let can = Abilities::of(hello);
        pact.heard(can.handshake);
        self.pieces.store(can.pieces, Ordering::Relaxed);
        if can.parks && self.medium.kind == "bluetooth" {
            self.health.may_park();
        }
    }

    /// Com um meio mais rápido a responder, o Bluetooth fica de reserva, calado. Sem ele, mede-se já:
    /// é por aqui que o controle pode ter de seguir.
    pub fn park(&self, on: bool) {
        if self.health.park(on) {
            self.ask();
        }
    }

    pub fn through_hotspot(&self, on: bool) {
        self.hotspot.store(on, Ordering::Relaxed);
    }

    pub fn is_hotspot(&self) -> bool {
        self.hotspot.load(Ordering::Relaxed)
    }
}
