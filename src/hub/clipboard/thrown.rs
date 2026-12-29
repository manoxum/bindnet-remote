//! O que se manda a um nó por gesto: largado na borda, ou levado a atravessar.
use std::path::PathBuf;

use super::super::{Hub, Peer};
use super::outgoing;

impl Hub {
    /// Envia a um nó o que foi largado na borda dele, se o interruptor e a versão o deixarem.
    pub fn throw_files(&mut self, node: &str, paths: Vec<PathBuf>) {
        let fits = |peer: &&mut Peer| peer.takes_drops() && peer.node.clipboard_files;
        if let Some(peer) = self.peers.get_mut(node).filter(fits) {
            outgoing::throw(peer, paths, None, true);
        }
    }

    /// O mesmo, para lá esperar pelo arrasto que vai atravessar, com o número que o `CARRY` repete.
    /// `false`: não se pode.
    pub(in crate::hub) fn carry_files(&mut self, node: &str, paths: Vec<PathBuf>, batch: u32) -> bool {
        let fits = |peer: &&mut Peer| peer.takes_carries() && peer.node.clipboard_files;
        let Some(peer) = self.peers.get_mut(node).filter(fits) else { return false };
        // Por referência não há arrasto que o mostre: confirma-se.
        let confirm = peer.takes_ghost();
        outgoing::throw(peer, paths, Some(batch), confirm);
        true
    }
}
