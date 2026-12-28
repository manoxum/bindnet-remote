//! Do lado que mostra: outro nó pede um visor para uma janela dele. Qualquer sistema serve.
use crate::appwindow::protocol::Welcome;
use crate::hub::Hub;

impl Hub {
    /// Outro nó pede um visor para uma janela dele.
    pub(in crate::hub) fn show_window(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Só de quem disse que sabe ser origem; o destino é qualquer sistema.
        if !peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_source) {
            return;
        }
        let welcome = Welcome { mine_to_control: peer.node.is_mine_to_control(), screen: peer.node.screen, busy: peer.window.is_some() || peer.unseated.view };
        if self.window_share.arrivals.admit(node, data, welcome, std::time::Instant::now()).is_none() {
            return;
        }
        peer.frameless = true;
        if let Err(problem) = self.viewer.open_shared(node, &peer.node.name) {
            peer.frameless = false;
            self.problems.network = format!("Não foi possível abrir a janela partilhada: {problem:#}");
        }
    }
}
