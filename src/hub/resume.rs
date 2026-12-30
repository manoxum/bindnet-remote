//! Uma quebra não mata a janela aberta aqui: enquanto a sessão durar ela fica à espera e, voltando o
//! nó, pede a imagem outra vez. Depois de este programa reiniciar, reabrir segue as regras de `restore`.
use super::Hub;
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, encode};

impl Hub {
    /// Caiu o último canal. Perder o acordo não passa por aqui: chama `lose` e não espera nada.
    pub(super) fn drop_out(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let waits = !peer.frameless && !peer.node.mobile && peer.by_adb().is_none();
        let kept = peer.window.take_if(|_| waits);
        self.lose(node);
        let (Some(window), Some(peer)) = (kept, self.peers.get_mut(node)) else { return };
        tell(&window.1, "A ligação caiu; a voltar a ligar…");
        peer.window = Some(window);
        peer.dropped = true;
        eprintln!("ligação perdida; a janela aberta fica à espera");
    }

    /// O nó voltou a apresentar-se.
    pub(super) fn resume(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.connected()) else { return };
        if std::mem::take(&mut peer.dropped) && peer.window.is_some() {
            // `lose` deixou de a contar: sem isto o canal podia trocar ou fechar a meio.
            peer.links.watch(true);
            eprintln!("ligação de volta; a janela pede a imagem outra vez");
            self.view_again(node);
        }
    }

    /// Acabada a sessão, a janela à espera fecha-se e o visor deixa de voltar sozinho.
    pub(super) fn end_views(&mut self) {
        for (id, peer) in &mut self.peers {
            if peer.node.screen && peer.node.is_mine_to_control() {
                continue;
            }
            self.restore.note(id, |open| open.view = false);
            // A janela de um monitor deste computador vale pelo acordo do outro sentido.
            if !(peer.unseated.guest_window && peer.node.uses_mine()) && std::mem::take(&mut peer.dropped) {
                peer.window = None;
            }
        }
    }
}

fn tell(screen: &crate::screen::viewer::Screen, text: &str) {
    screen.send(VIEW_INFO, &encode(&ViewInfo { error: text.into(), ..ViewInfo::default() }));
}
