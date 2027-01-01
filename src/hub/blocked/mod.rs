//! No Windows, uma janela de administrador e o ecrã seguro não aceitam os gestos deste programa. Só o
//! `bindnet-uac` lá chega, para quem foi autorizado (`hub/uac`); aos outros avisa-se dos dois lados e nada
//! fica premido. Só o ecrã seguro manda o ponteiro do outro para
//! casa; com uma janela de administrador ele fica, para poder clicar noutra e sair dela.
use bindnet_uac::Mode;
use tokio::time::{Duration, Instant};

use super::{Hub, Peer};
use crate::input::{Act, Barrier};
use crate::wire::frames::{BLOCKED, BUTTON, HELD, KEY, MOTION, POINTER, SCROLL, SENT_HOME, TEXT};

mod unseen;

const HERE: &str = "Janela de administrador: use o rato deste computador, ou clique noutra janela.";
pub const THERE: &str = "Janela de administrador: use o rato desse computador, ou clique noutra janela.";

/// Quanto dura, em quem controla, a borda fechada por cada aviso de ecrã seguro. Curto: se o aviso do
/// fim se perder numa troca de canal, a borda abre na mesma. O nó repete-o a cada segundo (`keep_walls`).
const WALL: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Blocked {
    here: Barrier,
    /// Há ou houve alguém a controlar enquanto dura: só então se avisa a pessoa daqui.
    warn: bool,
    /// O que estava premido por outro: a largada recusada repete-se quando voltar a ser aceite.
    stuck: Vec<Act>,
    /// Já se disse a quem vê este ecrã que há algo que a imagem não mostra.
    unseen: bool,
}

impl Blocked {
    /// Uma largada que o ecrã de agora recusa: repete-se quando ele sair.
    pub(super) fn owe(&mut self, act: Act) {
        self.stuck.push(act);
    }
}

impl Hub {
    pub(super) fn blocked_here(&mut self, barrier: Barrier) {
        (self.blocked.here, self.blocked.warn) = (barrier, false);
        self.tell_unseen();
        if barrier == Barrier::None {
            for act in std::mem::take(&mut self.blocked.stuck) {
                let _ = self.acts.send(act);
            }
            for peer in self.peers.values_mut().filter(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.hears_blocked)) {
                peer.links.send(BLOCKED, vec![0]);
            }
            return;
        }
        let inside: Vec<String> = self.peers.iter().filter(|(_, peer)| peer.entered || peer.is_controlling_me()).map(|(id, _)| id.clone()).collect();
        for node in &inside {
            self.tell_blocked(node);
            let Some(peer) = self.peers.get_mut(node) else { continue };
            for act in peer.held.release() {
                let _ = self.acts.send(act.clone());
                self.blocked.stuck.push(act);
            }
        }
        if barrier == Barrier::Secure {
            // Quem está autorizado para o ecrã bloqueado fica; os outros voltam a casa.
            let stay = inside.into_iter().filter(|node| self.uac_passes(node, barrier)).collect();
            self.send_home_but(&stay, "ecrã seguro (UAC ou bloqueio)");
        }
    }

    /// O ecrã seguro está à frente e este nó não lhe consegue mexer: entrar era ficar preso nele.
    /// Só a quem o acordo deixa controlar e sabe voltar quando lho pedem.
    pub(super) fn shuts_out(&self, node: &str) -> bool {
        let goes_home = |peer: &Peer| (peer.node.drives_me() || peer.lent) && peer.greeting.as_ref().is_some_and(|greeting| greeting.yields);
        self.peers.get(node).is_some_and(goes_home)
            && self.blocked.here == Barrier::Secure
            && self.uac_mode() != Some(Mode::Prompt)
            && !self.uac_passes(node, Barrier::Secure)
    }

    /// Tentou entrar assim: fica a saber porquê e o ponteiro volta logo para casa.
    pub(super) fn turn_away(&mut self, node: &str) {
        self.tell_blocked(node);
        if let Some(peer) = self.peers.get_mut(node) {
            peer.links.send(SENT_HOME, vec![]);
            // Os gestos da janela «Ver ecrã» não entram pela borda: têm de voltar a valer no fim.
            peer.sent_home = (!peer.is_watching_me()).then(Instant::now);
            peer.entered = false;
        }
    }

    /// Entrou, ou estava cá: fica a saber porque é que nada responde.
    pub(super) fn tell_blocked(&mut self, node: &str) {
        if self.blocked.here == Barrier::None || self.uac_passes(node, self.blocked.here) {
            return;
        }
        self.blocked.warn = true;
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.hears_blocked)) {
            // O segundo byte (ecrã seguro) é mais recente: um nó antigo só lê o primeiro.
            peer.links.send(BLOCKED, vec![1, u8::from(self.blocked.here == Barrier::Secure)]);
        }
    }

    /// Começou ou acabou a sessão assinada das janelas de administrador: o aviso acompanha-a.
    pub(super) fn retell_blocked(&mut self, node: &str) {
        if self.blocked.here == Barrier::None {
            return;
        }
        if !self.uac_passes(node, self.blocked.here) {
            return self.tell_blocked(node);
        }
        self.blocked.warn = false;
        if let Some(peer) = self.peers.get_mut(node) {
            peer.links.send(BLOCKED, vec![0]);
        }
    }

    /// O que dado agora se perdia ou ficava premido.
    pub(super) fn refuses_now(&self, kind: u8) -> bool {
        match self.blocked.here {
            Barrier::None => false,
            Barrier::Window => matches!(kind, KEY | TEXT | HELD),
            // Dados ao sistema, perdiam-se um a um; o último podia já passar e levar o cursor ao canto.
            Barrier::Secure => matches!(kind, KEY | BUTTON | TEXT | HELD | MOTION | POINTER | SCROLL),
        }
    }

    /// O outro nó diz que não nos pode obedecer. Só vale de quem controlamos.
    pub(super) fn node_blocked(&mut self, node: &str, data: &[u8]) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.is_mine_to_control()) else { return };
        peer.blocked = data.first() == Some(&1);
        peer.walled = (peer.blocked && data.get(1) == Some(&1)).then(Instant::now);
        peer.tell_window();
        self.tell(false);
    }

    pub(super) fn blocked_notice(&self) -> &'static str {
        if self.blocked.here != Barrier::None && self.blocked.warn { HERE } else { "" }
    }
}

impl Peer {
    /// Disse há pouco que tem o ecrã seguro à frente: o rato daqui não vai para lá.
    pub(super) fn is_walled(&self) -> bool {
        self.walled.is_some_and(|told| told.elapsed() < WALL)
    }
}
