//! «Abortar pedido», na janela que mostra um Windows com um UAC à frente. Dali só sai um Escape assinado, que no
//! UAC quer dizer «Não»: quem está na janela não vê o pedido inteiro, e por isso nunca o pode aprovar.
use bindnet_uac::{Gesture, Key, Mode, refuses};

use super::gate::{allows, knows};
use crate::hub::{Hub, Peer};
use crate::wire::bolt::Told;
use crate::wire::frames::{UAC_GESTURE, UAC_LINK, UAC_REFUSE};

impl Hub {
    /// No Windows: a quem vê este ecrã, o pode controlar e foi autorizado diz-se o desafio, mesmo sem o rato cá. Sem a
    /// autorização o botão aparecia lá e nunca fazia nada.
    pub(in crate::hub) fn offer_refusal(&mut self) {
        if self.uac_mode() != Some(Mode::Prompt) {
            return;
        }
        let new: Vec<String> = self.peers.iter().filter(|(id, peer)| peer.may_refuse() && !self.uac.told.contains(*id)).map(|(id, _)| id.clone()).collect();
        for node in new {
            self.send_uac(&node);
            self.uac.told.insert(node);
        }
    }

    /// No Windows: um gesto de quem não está cá com o rato só vale se for para recusar um UAC. Sem autorização nem
    /// chega ao ajudante: assinaturas erradas a mais fechavam a sessão a quem a tem.
    pub(in crate::hub) fn only_refuses(&self, node: &str, message: &[u8]) -> bool {
        self.uac_mode() == Some(Mode::Prompt)
            && self.peers.get(node).is_some_and(Peer::may_refuse)
            && refuses(message)
            && allows(Mode::Prompt, message) == Some(true)
    }
}

impl Peer {
    fn may_refuse(&self) -> bool {
        self.showing.is_some() && !self.windowed && self.node.drives_me() && self.trust.theirs.is_some_and(|key| knows(Mode::Prompt, &key))
    }

    /// Em quem controla: se a janela daqui pode recusar o que está à frente lá.
    fn refusable(&self) -> bool {
        self.uac.as_ref().is_some_and(|steering| steering.signer.mode() == Mode::Prompt)
            && self.greeting.as_ref().is_some_and(|greeting| greeting.can.uac_refusals)
    }

    pub(in crate::hub) fn tell_refusal(&self) {
        if let Some((_, window)) = self.window.as_ref().filter(|_| !self.frameless) {
            window.send(UAC_REFUSE, &[self.refusable().into()]);
            if self.shows_prompts() {
                window.send(UAC_LINK, &[self.can_ask().into()]);
                self.unlock_tells(&Told::May(self.may_unlock()));
            }
        }
    }

    /// A pessoa carregou em «Abortar pedido».
    pub(in crate::hub) fn refuse_prompt(&mut self) {
        if !self.refusable() || self.frameless {
            return;
        }
        let Some(steering) = self.uac.as_mut() else { return };
        for down in [true, false] {
            self.links.send(UAC_GESTURE, steering.signer.sign(Gesture::Key(Key::Escape, down)));
        }
    }
}
