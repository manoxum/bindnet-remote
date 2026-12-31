//! «Desfazer espelho»: a saída de emergência, dos dois lados. Quem tem a janela volta a tê-la, quem
//! a mostra fecha o visor, o que ia a atravessar cai e o rato volta a casa. Só usa mensagens que o
//! outro lado já conhece (fechar o visor e `VIEW_STOP`): não precisa dele a responder nem atualizado.
use super::Hub;
use crate::appwindow::log::note;
use crate::wire::frames::{LEAVE, VIEW_INFO, VIEW_STOP};
use crate::wire::messages::{ViewInfo, encode};

const UNDONE: &str = "Espelho desfeito neste computador.";

impl Hub {
    pub(in crate::hub) fn unmirror(&mut self) {
        note("«Desfazer espelho» pedido neste computador");
        for monitor in self.projected.keys().cloned().collect::<Vec<_>>() {
            self.unproject_monitor(&monitor);
        }
        self.return_windows();
        self.drop_offer(true);
        self.hide_ghost(true);
        self.end_carry(true);
        self.cancel_any_landing();
        let ids: Vec<String> = self.peers.keys().cloned().collect();
        for id in &ids {
            self.close_mirror(id);
        }
        // Também sem se julgar fora: uma captura presa larga-se na mesma.
        let before = self.pilot.target();
        self.pilot.let_go_all(&mut self.peers);
        self.crossed(before, None);
        self.arrange();
        self.tell(true);
    }

    /// O visor de uma janela de `node` aqui (ou um que não chegou a abrir): deixa de se pedir.
    fn close_mirror(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.viewer_cancelled |= peer.frameless && peer.window.is_none();
        if peer.frameless {
            if let Some((_, window)) = peer.window.take() {
                window.send(VIEW_INFO, &encode(&ViewInfo { error: UNDONE.into(), close: true, ..ViewInfo::default() }));
            }
            (peer.frameless, peer.borrowed, peer.recording) = (false, false, None);
            peer.drive(LEAVE, vec![]);
            peer.links.watch(peer.showing.is_some());
        }
        self.disown_window(node);
    }

    /// Diz à origem que nada daqui está a ver a janela dela. Com um ecrã dele aberto não se diz:
    /// o mesmo aviso parava-lhe a imagem.
    pub(in crate::hub) fn disown_window(&mut self, node: &str) {
        let Some(peer) = self.peers.get(node).filter(|peer| peer.connected() && peer.window.is_none()) else { return };
        if peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_source) {
            peer.links.send(VIEW_STOP, vec![]);
        }
    }
}
