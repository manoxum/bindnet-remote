//! Em quem vai ver: o que chega do Windows.
use super::{LEFT, REPLY, RESULT, REVEAL, Step, say};
use crate::hub::{Hub, Peer};
use bindnet_uac::Grant;

impl Hub {
    pub(super) fn uac_heard(&mut self, node: &str, kind: u8, data: &[u8]) {
        let Some(asked) = self.uac.enrol.asked.as_mut() else { return };
        match (&mut asked.step, kind) {
            // Uma só resposta: depois de revelar já não se aceita outra.
            (Step::Waiting(enrol), REPLY) => match enrol.take().and_then(|enrol| enrol.reveal(data).ok()) {
                Some((revealed, code, helper)) => {
                    asked.step = Step::Code { code, helper, typed: false };
                    if let Some(peer) = self.peers.get(node) {
                        say(peer, REVEAL, &revealed);
                    }
                }
                None => self.uac_failed("O outro computador respondeu mal. Recomece nos dois."),
            },
            (Step::Code { typed, .. }, RESULT) if granted(data).is_some_and(Grant::any) => {
                *typed = true;
                if let Some(peer) = self.peers.get_mut(node) {
                    peer.trust.given = granted(data);
                }
            }
            (Step::Code { .. }, RESULT) => self.uac_failed("O código não bateu certo. Recomece nos dois computadores."),
            // Com o código certo, o fim da conversa é o normal.
            (Step::Code { typed: true, .. } | Step::Failed(_), LEFT) => {}
            (_, LEFT) => self.uac_failed("A janela do outro computador fechou-se. Recomece nos dois."),
            _ => {}
        }
    }

    /// O que esse Windows diz que se pode fazer nele. É só para se mostrar.
    pub(super) fn uac_was_given(&mut self, node: &str, data: &[u8]) {
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| Peer::can_ask(peer))
            && let Some(given) = granted(data)
        {
            peer.trust.given = Some(given);
            self.tell(false);
        }
    }
}

fn granted(data: &[u8]) -> Option<Grant> {
    let [byte] = data else { return None };
    Grant::read(*byte)
}
