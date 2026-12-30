//! Quem cabe neste computador e o que acontece quando alguém sai.
use tokio::time::Instant;

use crate::hub::{Hub, Peer};

impl Hub {
    /// Larga o que o nó tem premido aqui; deixa de contar como mais um a controlar.
    pub(in crate::hub) fn leave_room(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node) {
            peer.held.release();
        }
        self.room.arbiter.leave(node);
        self.cancel_landing(node, false);
        self.settle_room();
        #[cfg(any(windows, target_os = "linux"))]
        if !self.peers.values().any(|peer| self.is_inside(peer)) {
            self.host.left();
        }
    }

    /// Está a ver ou a controlar este computador.
    pub(super) fn is_inside(&self, peer: &Peer) -> bool {
        peer.is_watching_me() || self.room.arbiter.present(&peer.node.id, Instant::now())
    }

    /// Ainda cabe mais um, ou este já cá está. Baixar o limite não põe ninguém fora.
    pub(in crate::hub) fn admits(&self, node: &str) -> bool {
        let inside = |peer: &&Peer| self.is_inside(peer);
        self.room.max == 0 || self.peers.get(node).is_some_and(|peer| inside(&peer)) || self.peers.values().filter(inside).count() < self.room.max
    }
}

impl super::Room {
    /// Há mais do que um a controlar agora.
    pub fn crowded(&self) -> bool {
        self.arbiter.crowded(tokio::time::Instant::now())
    }

    /// Ver `Arbiter::unplace`.
    pub fn unplace(&mut self, node: &str) {
        self.arbiter.unplace(node);
    }
}
