//! Entre quem vê e a janela dele: o que se lhe mostra do pedido e o que a pessoa lá fez.
use bindnet_uac::view::{Reply, Seen};

use super::Viewing;
use crate::hub::{Hub, Peer};
use crate::wire::frames::{UAC_REPLY, UAC_SEEN};
use crate::wire::pane::{Pane, is_ready};

#[derive(Default)]
pub struct Shelf {
    /// A janela aberta que disse saber mostrar pedidos. Por número: outra que se abra tem de o dizer também.
    ready: Option<u64>,
    /// O pedido que a pessoa deixou para responder lá: não volta a aparecer aqui.
    left: Vec<u8>,
}

impl Hub {
    /// Da janela: que sabe mostrar pedidos, ou o que a pessoa fez num.
    pub(in crate::hub) fn uac_replied(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let Some(window) = peer.window.as_ref().map(|(id, _)| *id) else { return };
        if is_ready(data) {
            peer.shelf.ready = Some(window);
        } else if peer.shows_prompts()
            && peer.takes(UAC_REPLY)
            && !peer.gated()
            && let Some(reply) = Reply::read(data)
        {
            peer.reply_view(reply);
        }
    }
}

impl Peer {
    /// Há uma janela aberta que sabe mostrar um pedido.
    pub(super) fn shows_prompts(&self) -> bool {
        !self.frameless && self.window.as_ref().is_some_and(|(id, _)| self.shelf.ready == Some(*id))
    }

    #[cfg(test)]
    pub(in crate::hub) fn shelf_empty(&self) -> bool {
        self.shelf.ready.is_none()
    }

    pub(super) fn left_there(&self, challenge: &[u8]) -> bool {
        self.shelf.left == challenge
    }

    /// O que a pessoa fez no pedido, com o número da imagem que tinha à frente.
    pub fn reply_view(&mut self, reply: Reply) {
        let Some(viewing) = self.view.as_mut() else { return };
        // Quem vai responder lá vê lá como acabou.
        viewing.answered = reply != Reply::Leave && (viewing.answered || matches!(reply, Reply::Click(..) | Reply::Press(..)));
        let challenge = viewing.challenge.clone();
        self.say_view(&reply.write());
        if reply == Reply::Leave {
            self.shelf.left = challenge;
            self.leave_view();
        }
    }

    pub(super) fn pane(&self, pane: &Pane) {
        if self.shows_prompts()
            && let Some((_, screen)) = &self.window
        {
            screen.send(UAC_SEEN, &pane.write());
        }
    }

    /// Mostra o que acabou de chegar.
    pub(super) fn show_seen(&mut self, seen: &Seen) {
        let Some(viewing) = self.view.as_mut() else { return };
        let pane = match seen {
            Seen::Nothing | Seen::Over => return,
            Seen::Refused => Pane::Again,
            Seen::Picture(number) => {
                let Some(pane) = viewing.painted(*number) else { return };
                pane
            }
        };
        // Continua à frente: o que se fez não o fechou.
        viewing.answered = false;
        self.pane(&pane);
    }

    /// A conversa acabou; `known`: sabe-se como.
    pub(in crate::hub) fn view_gone(&mut self, known: bool) {
        if let Some(viewing) = self.view.take() {
            self.pane(if viewing.answered && !known { &Pane::Unknown } else { &Pane::Gone });
        }
    }
}

impl Viewing {
    fn painted(&self, number: u32) -> Option<Pane> {
        let picture = self.board.picture()?;
        let (width, height) = picture.size();
        let (width, height) = (width.try_into().ok()?, height.try_into().ok()?);
        Some(Pane::Picture { number, width, height, word: self.word.clone(), pixels: picture.pixels().concat() })
    }
}
