//! O ecrã seguro não vai na imagem: quem só vê ficava a olhar para um ecrã parado, sem saber que há um
//! UAC à espera. Diz-se a todas as janelas que mostram este computador, mesmo às de quem pode responder.
use bindnet_uac::Mode;

use super::{Hub, Peer};
use crate::input::Barrier;
use crate::wire::frames::{BLOCKED, VIEW_INFO};
use crate::wire::messages::{ViewInfo, encode};

/// Segundos que o aviso dura sem outro. Repete-se a cada um: perdido o do fim, sai sozinho.
const LASTS: u8 = 4;

impl Hub {
    /// Com o acesso ao UAC ligado, o ajudante trata dele e só se sabe pelo desafio.
    fn hides_screen(&self) -> bool {
        self.blocked.here == Barrier::Secure || matches!(self.uac_mode(), Some(Mode::Prompt | Mode::Lock)) || self.uac.unlock.open
    }

    pub(in crate::hub) fn tell_unseen(&mut self) {
        let hides = self.hides_screen();
        if !std::mem::replace(&mut self.blocked.unseen, hides) && !hides {
            return;
        }
        let locked = self.uac_mode() == Some(Mode::Lock) || self.uac.unlock.open;
        let note = encode(&ViewInfo { unseen: Some(if hides { LASTS } else { 0 }), locked, ..ViewInfo::default() });
        // A quem só tem uma janela emprestada não se diz que este computador está bloqueado.
        let reads = |peer: &&Peer| peer.showing.is_some() && !peer.windowed && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.shows_unseen);
        for peer in self.peers.values().filter(reads) {
            peer.links.send(VIEW_INFO, note.clone());
        }
        self.offer_refusal();
    }

    /// Repete a quem controla este computador que o ecrã seguro continua à frente. Dito só a quem batia na
    /// borda, ela reabria a cada segundo: o rato entrava, era devolvido, e andava aos saltos.
    pub(in crate::hub) fn keep_walls(&self) {
        if self.blocked.here != Barrier::Secure || self.uac_mode() == Some(Mode::Prompt) {
            return;
        }
        let hears = |peer: &Peer| peer.node.drives_me() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.hears_blocked);
        for (node, peer) in self.peers.iter().filter(|(_, peer)| hears(peer)) {
            if !self.uac_passes(node, Barrier::Secure) {
                peer.links.send(BLOCKED, vec![1, 1]);
            }
        }
    }
}
