// «Parar» o controle vale também para a janela «Ver ecrã»: continua a ver, deixa de mandar.
use super::super::peer::Peer;
use crate::wire::frames::{BUTTON, KEY, LEAVE, POINTER, SCROLL, UAC_REFUSE, UAC_REPLY, UNLOCK_ASK, VIEW, VIEW_INFO};
use crate::wire::messages::{ViewInfo, encode};

const STOPPED: &str = "Controle parado: só está a ver. Para voltar a controlar, carregue em «Controlar» no Bindnet.";

impl Peer {
    /// O que a janela aberta aqui com o ecrã dele pode mandar.
    pub(in crate::hub) fn takes(&self, kind: u8) -> bool {
        // O pedido de imagem passa sempre: quem mostra é que decide.
        kind == VIEW
            || (self.node.is_mine_to_control() || self.borrowed)
                && !(self.stopped && matches!(kind, POINTER | BUTTON | KEY | SCROLL | UAC_REFUSE | UAC_REPLY | UNLOCK_ASK))
    }

    /// `steering`: se o controle estava ligado antes desta mudança.
    pub(in crate::hub) fn stop_switched(&mut self, steering: bool) {
        if steering == self.node.enabled {
            return;
        }
        self.stopped = !self.node.enabled;
        let Some((_, window)) = self.window.clone() else { return };
        if self.stopped {
            // O que ficou premido pela janela larga-se.
            self.drive(LEAVE, vec![]);
            window.send(VIEW_INFO, &encode(&ViewInfo { error: STOPPED.into(), ..ViewInfo::default() }));
        } else if let Some(request) = self.usage.view() {
            // Recomeçar a imagem tira o aviso da janela.
            self.links.send(VIEW, encode(&request));
        }
    }
}
