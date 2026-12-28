//! Uma janela de administrador em foco (Windows) não aceita os gestos deste programa. Não se contorna:
//! avisa-se dos dois lados, o ponteiro do outro volta para casa e nada fica premido.
use super::Hub;
use crate::input::Act;
use crate::wire::frames::{BLOCKED, BUTTON, HELD, KEY, TEXT};

const HERE: &str = "Janela de administrador: use o rato deste computador.";
pub const THERE: &str = "Janela de administrador: use o rato desse computador.";

#[derive(Default)]
pub struct Blocked {
    here: bool,
    /// Há ou houve alguém a controlar enquanto dura: só então se avisa a pessoa daqui.
    warn: bool,
    /// O que estava premido por outro: a largada recusada repete-se quando voltar a ser aceite.
    stuck: Vec<Act>,
}

impl Hub {
    pub(super) fn blocked_here(&mut self, on: bool) {
        (self.blocked.here, self.blocked.warn) = (on, false);
        if !on {
            for act in std::mem::take(&mut self.blocked.stuck) {
                let _ = self.acts.send(act);
            }
            for peer in self.peers.values_mut().filter(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.hears_blocked)) {
                peer.links.send(BLOCKED, vec![0]);
            }
            return;
        }
        let inside: Vec<String> = self.peers.iter().filter(|(_, peer)| peer.entered || peer.is_controlling_me()).map(|(id, _)| id.clone()).collect();
        for node in &inside {
            self.tell_blocked(node);
            let Some(peer) = self.peers.get_mut(node) else { continue };
            for act in peer.held.release() {
                let _ = self.acts.send(act.clone());
                self.blocked.stuck.push(act);
            }
        }
        self.send_home();
    }

    /// Entrou, ou estava cá: fica a saber porque é que nada responde.
    pub(super) fn tell_blocked(&mut self, node: &str) {
        if !self.blocked.here {
            return;
        }
        self.blocked.warn = true;
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.hears_blocked)) {
            peer.links.send(BLOCKED, vec![1]);
        }
    }

    /// Teclas e botões dados agora perdiam-se ou ficavam premidos.
    pub(super) fn refuses_now(&self, kind: u8) -> bool {
        self.blocked.here && matches!(kind, KEY | BUTTON | TEXT | HELD)
    }

    /// O outro nó diz que não nos pode obedecer. Só vale de quem controlamos.
    pub(super) fn node_blocked(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        peer.blocked = data.first() == Some(&1);
        peer.tell_window();
        self.tell(false);
    }

    pub(super) fn blocked_notice(&self) -> &'static str {
        if self.blocked.here && self.blocked.warn { HERE } else { "" }
    }
}
