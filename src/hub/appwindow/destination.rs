//! Do lado que mostra: outro nó pede um visor para uma janela dele. Qualquer sistema serve.
use super::drag::SEEING_HERE;
use crate::appwindow::log::note;
use crate::appwindow::protocol::Welcome;
use crate::hub::Hub;

impl Hub {
    /// Outro nó pede um visor para uma janela dele.
    pub(in crate::hub) fn show_window(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Só de quem disse que sabe ser origem; o destino é qualquer sistema.
        if !peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_source) {
            return note("janela de outro nó recusada: não anunciou ser origem");
        }
        let welcome = Welcome { mine_to_control: peer.node.is_mine_to_control(), screen: peer.node.screen, busy: peer.window.is_some() || peer.unseated.view };
        let admitted = self.window_share.arrivals.admit(node, data, welcome, std::time::Instant::now());
        let Some(open) = admitted else {
            if !welcome.mine_to_control || !welcome.screen {
                self.disown_window(node);
                return note("janela de outro nó recusada: o acordo não deixa controlá-lo e ver o ecrã");
            }
            if welcome.busy {
                note("janela de outro nó recusada: já há aqui um ecrã dele aberto");
                return self.warn_window(SEEING_HERE);
            }
            return note("janela de outro nó recusada: pedido repetido ou estragado");
        };
        note("a abrir o visor de uma janela de outro nó");
        (peer.frameless, peer.borrowed, peer.viewer_cancelled) = (true, open.granted, false);
        if let Err(problem) = self.viewer.open_shared(node, &peer.node.name) {
            (peer.frameless, peer.borrowed) = (false, false);
            note("o visor da janela não abriu");
            self.problems.network = format!("Não foi possível abrir a janela partilhada: {problem:#}");
            // A origem tem a janela escondida: que a reponha já.
            self.disown_window(node);
        }
    }
}
