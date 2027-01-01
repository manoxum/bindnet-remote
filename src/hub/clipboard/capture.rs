//! Um nó antigo, que não recebe todas as cópias (ver `shared`): com uma sessão de ecrã aberta recebe
//! já as capturas de ecrã. São os que veem este computador e mandam nele, e os de uma janela em uso há pouco.
use super::super::{Hub, Peer};
use super::{chain, image};

impl Hub {
    /// O vigia só corre se houver com quem partilhar.
    pub(in crate::hub) fn watch_copies(&mut self) {
        let wanted = !self.sharers().is_empty() || self.peers.values().any(|peer| peer.window.is_some() || peer.showing.is_some());
        self.copies.set(wanted);
    }

    /// Os nós com uma janela em uso aqui, ou que estão a ver este computador e mandam nele.
    pub(super) fn screen_sessions(&self) -> Vec<String> {
        let shared = |peer: &Peer| chain::in_use(peer) || peer.showing.is_some() && peer.node.drives_me();
        let fits = |(id, peer): &(&String, &Peer)| shared(peer) && image::takes(peer) && peer.connected() && !peer.gated() && !self.session.locks.held(id);
        self.peers.iter().filter(fits).map(|(id, _)| id.clone()).collect()
    }
}
