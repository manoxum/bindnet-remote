//! Responder a um UAC, e mexer nas janelas de administrador e no ecrã bloqueado, de um Windows que o
//! autorizou (docs/SoT/uac-control.md). No controlado só se transporta: quem confere as assinaturas e
//! injeta é o `bindnet-uac`, que corre como SYSTEM.
//! No controlador assinam-se só os gestos que passam pela borda, com o ecrã de lá à vista.
use std::collections::BTreeSet;

use bindnet_uac::{Mode, Signer};

use super::{Hub, Peer};
use crate::input::Barrier;
use crate::wire::frames::UAC;

mod enrol;
mod gate;
pub(super) mod given;
pub(super) mod keys;
mod lock;
mod offer;
mod refuse;
mod retire;
pub(super) mod scope;
mod steering;
mod view;

#[cfg(test)]
pub use enrol::ELEVATED;
pub use enrol::{Admits, Watches};
#[cfg(test)]
pub use gate::{AUTHORIZED, FORWARDED};
#[cfg(test)]
pub use given::GRANTED;
pub use given::Part;
pub use lock::Bolt;
#[cfg(test)]
pub use lock::{ASKED, NEAR, here::HELPER, here::TOLD};
pub use offer::{Trust, met};
#[cfg(test)]
pub use retire::{RETIRED, record};
pub use scope::Scope;
pub use steering::Steering;
pub use view::{Shelf, Viewing};

#[derive(Default)]
pub struct Uac {
    /// O desafio do ajudante deste computador enquanto há um UAC, o bloqueio ou uma janela de administrador.
    here: Vec<u8>,
    /// Nas janelas de administrador e no bloqueio: quem já mostrou estar autorizado, e quem se viu que não está. A
    /// estes não se pede que assinem: ficavam sem o rato.
    pub(super) proven: BTreeSet<String>,
    refused: BTreeSet<String>,
    /// Autorizados que chegaram com outro já a controlar: nesta sessão não assinam.
    late: BTreeSet<String>,
    /// Quem só vê o ecrã e já sabe deste UAC, para o poder recusar.
    told: BTreeSet<String>,
    /// A visão do UAC de agora, e a quem se ofereceu.
    seen: view::Offered,
    pub(super) unlock: lock::Unlocking,
    /// A ligação inicial, em qualquer dos lados.
    enrol: enrol::Enrolling,
    retire: retire::Retiring,
    /// Quando se viu o que está autorizado neste Windows.
    looked: Option<tokio::time::Instant>,
}

impl Hub {
    pub(super) fn uac_here(&mut self, challenge: Vec<u8>) {
        self.uac.here = challenge;
        self.uac.told.clear();
        self.tell_unseen();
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
                    // Bloqueado, o ecrã já recusa a largada quando o desafio chega.
                    if Mode::of(&self.uac.here) == Some(Mode::Lock) {
                        self.blocked.owe(act.clone());
                    }
                    let _ = self.acts.send(act);
                }
            }
        }
    }

    pub(super) fn uac_mode(&self) -> Option<Mode> {
        Mode::of(&self.uac.here)
    }

    /// Este nó pode mexer agora, assinando, nas janelas de administrador ou no ecrã bloqueado daqui.
    /// No bloqueio só a chave que ele disse e que está autorizada: os outros não ficam presos à espera.
    pub(super) fn uac_serves(&self, node: &str) -> bool {
        let Some(peer) = self.peers.get(node) else { return false };
        let able = peer.greeting.as_ref().is_some_and(|greeting| match self.uac_mode() {
            Some(Mode::Window) => greeting.can.signs_windows,
            Some(Mode::Lock) => greeting.can.signs_lock && peer.trust.theirs.is_some_and(|key| gate::knows(Mode::Lock, &key)),
            _ => false,
        });
        // Quem só vê não assina nada.
        able && peer.node.drives_me() && !self.uac.refused.contains(node) && !self.uac.late.contains(node)
    }

    /// O que este computador não aceita agora passa assinado para este nó.
    pub(super) fn uac_passes(&self, node: &str, barrier: Barrier) -> bool {
        let mode = match barrier {
            Barrier::Window => Mode::Window,
            Barrier::Secure => Mode::Lock,
            Barrier::None => return false,
        };
        self.uac_mode() == Some(mode) && self.uac_serves(node)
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
        let signs = |peer: &&mut Peer| peer.node.drives_me() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.signs_uac);
        if let Some(peer) = self.peers.get_mut(node).filter(signs) {
            peer.links.send(UAC, challenge);
        }
    }

    /// O nó que controlamos tem um UAC, o ecrã bloqueado ou uma janela de administrador, ou deixou de ter.
    pub(super) fn node_uac(&mut self, node: &str, challenge: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        if let Some(steering) = peer.uac.as_mut().filter(|steering| steering.signer.answers(challenge)) {
            steering.open = true;
            peer.links.forget_held();
            peer.tell_refusal();
            return;
        }
        let signer = keys::identity(&self.dir, node).and_then(|identity| Signer::answer(identity, challenge).ok());
        peer.uac = signer.map(|signer| Box::new(Steering::new(signer)));
        if peer.uac.is_some() {
            peer.links.forget_held();
        }
        peer.tell_refusal();
    }
}
