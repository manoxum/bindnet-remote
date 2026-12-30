//! Quem pode receber uma janela daqui, pelo acordo, pelo HELLO e pelo que a pessoa emprestou.
use crate::appwindow::origin::Gate;
use crate::hub::Hub;
use crate::wire::frames::Side;

impl Hub {
    /// O que o acordo e o HELLO dizem deste nó, agora.
    pub(super) fn gate(&self, node: &str) -> Gate {
        let Some(peer) = self.peers.get(node).filter(|peer| peer.connected()) else { return Gate::default() };
        let shows_windows = peer.greeting.as_ref().is_some_and(|greeting| greeting.can.windows);
        // Emprestada pela pessoa daqui: vale só enquanto for este nó a mostrar a janela.
        let lent = peer.lent && self.window_share.origin.window_of(node).flatten().is_some();
        Gate { controls_me: peer.node.drives_me() || lent, screen: peer.node.screen || lent, shows_windows }
    }

    pub(in crate::hub) fn may_receive(&self, node: &str) -> bool {
        let gate = self.gate(node);
        gate.controls_me && gate.screen && gate.shows_windows
    }

    /// Que nó está para lá de cada borda: primeiro quem entrou por ela, depois a grelha.
    pub(in crate::hub) fn window_sides(&self) -> Vec<(Side, String)> {
        let mut sides = self.beside();
        sides.retain(|(_, node)| self.may_receive(node));
        sides
    }
}
