//! Responder a um UAC, e mexer nas janelas de administrador, de um Windows que o autorizou (docs/SoT/uac-control.md). No controlado só
//! se transporta: quem confere as assinaturas e injeta é o `bindnet-uac`, que corre como SYSTEM.
//! No controlador assinam-se só os gestos que passam pela borda, com o ecrã de lá à vista.
use std::collections::BTreeSet;
use std::path::Path;

use bindnet_uac::{Mode, Signer};

use super::{Hub, Peer};
use crate::wire::frames::UAC;
use crate::wire::messages::Greeting;

mod gate;
pub(super) mod keys;
mod steering;

#[cfg(all(test, not(windows)))]
pub use gate::AUTHORIZED;
pub use steering::Steering;

#[derive(Default)]
pub struct Uac {
    /// O desafio do ajudante deste computador enquanto há um UAC ou uma janela de administrador.
    here: Vec<u8>,
    /// Nas janelas de administrador: quem já mostrou estar autorizado, e quem se viu que não está. A
    /// estes não se pede que assinem: ficavam sem o rato.
    pub(super) proven: BTreeSet<String>,
    refused: BTreeSet<String>,
    /// Autorizados que chegaram com outro já a controlar: nesta sessão não assinam.
    late: BTreeSet<String>,
}

impl Hub {
    pub(super) fn uac_here(&mut self, challenge: Vec<u8>) {
        self.uac.here = challenge;
        self.uac.proven.clear();
        self.uac.late.clear();
        let open = !self.uac.here.is_empty();
        // O fim diz-se a todos os que o controlam: quem saiu a meio não fica a assinar para nada.
        let told: Vec<String> = self.peers.iter().filter(|(_, peer)| !open || peer.entered || peer.is_controlling_me()).map(|(id, _)| id.clone()).collect();
        for node in told {
            self.send_uac(&node);
            self.retell_blocked(&node);
            // O que estava premido larga-se: daqui em diante só conta o que for assinado.
            let signs = open && (self.uac_mode() == Some(Mode::Prompt) || self.uac_serves(&node));
            if let Some(peer) = self.peers.get_mut(&node).filter(|_| signs) {
                for act in peer.held.release() {
                    let _ = self.acts.send(act);
                }
            }
        }
    }

    fn uac_mode(&self) -> Option<Mode> {
        Mode::of(&self.uac.here)
    }

    /// Este nó pode mexer agora nas janelas de administrador daqui, assinando.
    pub(super) fn uac_serves(&self, node: &str) -> bool {
        self.uac_mode() == Some(Mode::Window)
            && !self.uac.refused.contains(node)
            && !self.uac.late.contains(node)
            && self.peers.get(node).is_some_and(|peer| peer.node.controls_me() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.signs_windows))
    }

    /// Entrou com o UAC já aberto. Quem não estava autorizado pode ter sido entretanto.
    pub(super) fn tell_uac(&mut self, node: &str) {
        self.uac.refused.remove(node);
        if !self.uac.here.is_empty() {
            self.send_uac(node);
            self.retell_blocked(node);
        }
    }

    fn send_uac(&mut self, node: &str) {
        let served = self.uac_mode() == Some(Mode::Prompt) || self.uac_serves(node);
        let challenge = if served { self.uac.here.clone() } else { vec![] };
        let signs = |peer: &&mut Peer| peer.node.controls_me() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.signs_uac);
        if let Some(peer) = self.peers.get_mut(node).filter(signs) {
            peer.links.send(UAC, challenge);
        }
    }

    /// O nó que controlamos tem um UAC ou uma janela de administrador, ou deixou de ter.
    pub(super) fn node_uac(&mut self, node: &str, challenge: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        if let Some(steering) = peer.uac.as_mut().filter(|steering| steering.signer.answers(challenge)) {
            steering.open = true;
            peer.links.forget_held();
            return;
        }
        let signer = keys::identity(&self.dir, node).and_then(|identity| Signer::answer(identity, challenge).ok());
        peer.uac = signer.map(|signer| Box::new(Steering::new(signer)));
        if peer.uac.is_some() {
            peer.links.forget_held();
        }
    }
}

/// Apresentou-se: um Windows que controlamos fica com uma chave pronta a autorizar.
pub(super) fn met(dir: &Path, peer: &Peer, greeting: &Greeting) {
    if greeting.os == "windows" && peer.node.is_mine_to_control() {
        let _ = keys::identity(dir, &peer.node.id);
    }
}
