//! Em quem vai ver: o que chega do Windows.
use super::{LEFT, REPLY, RESULT, REVEAL, Step, say};
use crate::hub::Hub;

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
            (Step::Code { typed, .. }, RESULT) if data == [1] => *typed = true,
            (Step::Code { .. }, RESULT) => self.uac_failed("O código não bateu certo. Recomece nos dois computadores."),
            // Com o código certo, o fim da conversa é o normal.
            (Step::Code { typed: true, .. } | Step::Failed(_), LEFT) => {}
            (_, LEFT) => self.uac_failed("A janela do outro computador fechou-se. Recomece nos dois."),
            _ => {}
        }
    }
}
