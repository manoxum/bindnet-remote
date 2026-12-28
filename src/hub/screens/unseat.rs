//! Um nó que sai da grelha deixa de ter o que este computador lhe fazia: o monitor extra, a janela
//! «Ver ecrã», o controlo e o que havia para repor. A célula do controlo e a do ecrã externo contam
//! em separado, para que passar de um para o outro não deixe o anterior pendurado.
use super::super::Hub;
use crate::ipc::Node;
use crate::wire::frames::{LEAVE, VIEW_INFO, VIEW_STOP};
use crate::wire::messages::{ViewInfo, encode};

/// O que se retirou da grelha e não volta a abrir sem um clique ou uma célula nova.
#[derive(Default)]
pub struct Unseated {
    pub view: bool,
    pub monitor: bool,
    /// A janela aberta aqui é um monitor que ele nos dá, e não o «Ver ecrã».
    pub guest_window: bool,
}

impl Node {
    /// Tem célula de controlo: a do nó inteiro, a borda ou uma por monitor.
    fn seated(&self) -> bool {
        self.x != 0 || self.y != 0 || !self.side.is_empty() || !self.screens.is_empty()
    }

    /// (controlo, ecrã externo): a célula que havia e deixou de haver. Uma sessão acabada não conta.
    pub(crate) fn lost_cells(&self, after: &Node) -> (bool, bool) {
        let control = !self.mode.is_empty() && !after.mode.is_empty() && self.seated() && !after.seated();
        let display = !self.display.is_empty() && !after.display.is_empty() && !self.monitor_side.is_empty() && after.monitor_side.is_empty();
        (control, display)
    }
}

/// Fecha a janela do outro lado, com a razão.
fn gone(text: &str) -> Vec<u8> {
    encode(&ViewInfo { error: text.into(), close: true, ..ViewInfo::default() })
}

impl Hub {
    /// Depois de cada configuração: o que perdeu a célula acaba já.
    pub fn unseat(&mut self, node: &str, (control, display): (bool, bool)) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.unseated.view = !peer.node.seated() && (peer.unseated.view || control);
        peer.unseated.monitor = peer.node.monitor_side.is_empty() && (peer.unseated.monitor || display);
        if display {
            (peer.offered, peer.unsent) = (false, false);
            if std::mem::take(&mut peer.monitor) {
                peer.showing = None;
                if peer.node.mobile {
                    peer.links.send(VIEW_STOP, br#"{"extend":true}"#.to_vec());
                } else {
                    peer.links.send(VIEW_INFO, gone("O monitor extra foi retirado no outro computador."));
                }
            }
            self.restore.note(node, |open| open.monitor = false);
        }
        if control {
            if !peer.unseated.guest_window
                && let Some((_, window)) = peer.window.take()
            {
                window.send(VIEW_INFO, &gone("Este computador saiu da grelha."));
                peer.recording = None;
                peer.drive(LEAVE, vec![]);
                peer.links.send(VIEW_STOP, vec![]);
            }
            self.restore.note(node, |open| open.view = false);
        }
        if control || display {
            peer.links.watch(peer.showing.is_some() || peer.window.is_some());
            peer.awaiting_pin &= self.restore.open(node) != Default::default();
        }
    }
}
