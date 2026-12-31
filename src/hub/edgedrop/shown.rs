//! Os gestos sobre a referência que está à vista cá.
use super::note::note;
use super::out::Gesture;
use crate::dropzone;
use crate::hub::Hub;
use crate::input::keys;
use crate::wire::frames::{BUTTON, KEY, read_code};

impl Hub {
    /// A referência que o rato daqui leva: sair deste computador desiste; o largar que ainda
    /// chegou pela captura também a larga.
    pub(in crate::hub) fn ghost_follows(&mut self, gesture: Gesture) {
        if !self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.local) {
            return;
        }
        if self.pilot.target().is_some() {
            if !self.resume_there() {
                self.hide_ghost(true);
            }
        } else if gesture == Gesture::Released {
            dropzone::land();
        }
    }

    /// Com a referência de um nó que controla este: o largar e o Escape dele são para ela.
    pub(super) fn ghost_takes(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if self.home_takes(node, kind, data) {
            return false;
        }
        if self.carry.land.ghost.as_ref().is_none_or(|ghost| ghost.node != node || ghost.local) {
            return false;
        }
        // Deixou de mandar aqui, ou a sessão está trancada: a referência acaba e o gesto segue as regras.
        if self.refuses_now(kind) || !self.peers.get(node).is_some_and(|peer| peer.node.drives_me()) {
            note("referência: este computador está trancado, ou o nó deixou de mandar aqui");
            self.hide_ghost(true);
            return false;
        }
        match (kind, read_code(data)) {
            (BUTTON, Some((code, false))) if code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1 => dropzone::land(),
            (KEY, Some((keys::ESCAPE, true))) => {
                note("referência: Escape do nó");
                self.hide_ghost(true);
            }
            _ => return false,
        }
        true
    }
}
