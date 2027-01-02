//! Ver um UAC dentro da projeção (docs/SoT/uac-view.md), do lado do Windows: escolhe-se a quem se oferece e
//! transporta-se. O que passa vai cifrado entre o `bindnet-uac` e quem vê; daqui não se lê nem se muda nada.
use std::collections::BTreeSet;
use std::time::Duration;

use bindnet_uac::view::HELLO_SIZE;
use bindnet_uac::{CHALLENGE_SIZE, Mode};
use tokio::time::Instant;

use super::gate;
use crate::hub::{Hub, Peer};
use crate::link::Session;
use crate::wire::frames::UAC_VIEW;

mod pane;
mod watch;

pub use pane::Shelf;
pub use watch::Viewing;

/// Quem recebe a oferta e não responde durante isto não tem onde a mostrar: passa-se ao seguinte.
const ANSWERS: Duration = Duration::from_millis(1200);

/// O desafio e a oferta, numa só moldura.
const OFFERED: usize = CHALLENGE_SIZE + HELLO_SIZE;

#[derive(Default)]
pub struct Offered {
    /// O que o ajudante disse ao abrir o canal; fica completo com a segunda mensagem.
    offer: Vec<u8>,
    /// A quem se ofereceu, quando, e se já respondeu.
    to: Option<(String, Instant, bool)>,
    /// O ajudante aceitou a resposta: já mandou algo.
    begun: bool,
    /// Não quiseram ou não puderam, neste mesmo pedido: uma oferta nova não volta a passar por eles.
    declined: BTreeSet<String>,
    /// O pedido a que se referem.
    of: Vec<u8>,
    /// Mandou-se fechar: o que ainda vinha a caminho já não conta, até o canal dizer que fechou.
    closing: bool,
}

impl Hub {
    /// Do ajudante; vazio: o canal fechou.
    pub(in crate::hub) fn uac_view_here(&mut self, message: Vec<u8>) {
        if message.is_empty() {
            return self.view_over();
        }
        let seen = &mut self.uac.seen;
        if seen.closing {
            return;
        }
        if seen.offer.is_empty() && seen.of != message {
            (seen.of, seen.declined) = (message.clone(), BTreeSet::new());
        }
        if seen.offer.len() < OFFERED {
            seen.offer.extend_from_slice(&message);
            return self.offer_view();
        }
        if let Some((node, _, true)) = &seen.to
            && let Some(peer) = self.peers.get(node)
        {
            seen.begun = true;
            peer.links.send(UAC_VIEW, message);
        }
    }

    fn view_over(&mut self) {
        let seen = &mut self.uac.seen;
        (seen.offer, seen.closing) = (vec![], false);
        let begun = std::mem::take(&mut seen.begun);
        let Some((node, _, answered)) = seen.to.take() else { return };
        if let Some(peer) = self.peers.get(&node) {
            peer.links.send(UAC_VIEW, vec![]);
        }
        // O ajudante não aceitou a resposta: a oferta seguinte é para outro.
        if answered && !begun {
            seen.declined.insert(node);
        }
    }

    /// Ao primeiro que o pode ver. Uma só pessoa de cada vez; as outras ficam com o aviso.
    fn offer_view(&mut self) {
        if self.uac.seen.to.is_some() || self.uac.seen.offer.len() != OFFERED || Mode::of(&self.uac.seen.offer) != Some(Mode::Prompt) {
            return;
        }
        let Some((node, peer)) = self.peers.iter().find(|(id, _)| self.may_view(id) && !self.uac.seen.declined.contains(*id)) else { return };
        peer.links.send(UAC_VIEW, self.uac.seen.offer.clone());
        self.uac.seen.to = Some((node.clone(), Instant::now(), false));
    }

    /// De quem vê; vazio: não pode, ou já não quer.
    pub(in crate::hub) fn uac_view_answered(&mut self, node: &str, message: Vec<u8>) {
        let may = self.may_view(node);
        let Some((_, _, answered)) = self.uac.seen.to.as_mut().filter(|(to, ..)| to == node) else { return };
        // A primeira é a resposta à oferta, que tem um só tamanho; as outras são mais pequenas.
        let fits = if *answered { message.len() <= HELLO_SIZE } else { message.len() == HELLO_SIZE };
        if message.is_empty() || !fits || !may {
            return self.uac_view_left(node);
        }
        *answered = true;
        gate::view_forward(message);
    }

    /// Saiu ou deixou de poder. Com a conversa começada, fecha-se o canal: o ajudante oferece outra, com chaves novas.
    pub(in crate::hub) fn uac_view_left(&mut self, node: &str) {
        let Some((_, _, answered)) = self.uac.seen.to.take_if(|(to, ..)| to == node) else { return };
        if answered {
            (self.uac.seen.offer, self.uac.seen.closing, self.uac.seen.begun) = (vec![], true, false);
            gate::view_close();
            if let Some(peer) = self.peers.get(node) {
                peer.links.send(UAC_VIEW, vec![]);
            }
        } else {
            self.uac.seen.declined.insert(node.into());
            self.offer_view();
        }
    }

    /// Um nó trancado aqui não vê nada, mesmo a meio.
    fn may_view(&self, node: &str) -> bool {
        !self.session.locks.held(node) && self.peers.get(node).is_some_and(Peer::may_view)
    }

    /// Várias vezes por segundo: dos dois lados, larga-se o que deixou de valer.
    pub(in crate::hub) fn uac_view_tick(&mut self) {
        self.peers.values_mut().for_each(Peer::view_alive);
        self.peers.values_mut().for_each(Peer::bolt_tick);
        let Some((node, since, answered)) = self.uac.seen.to.clone() else { return self.offer_view() };
        if !self.may_view(&node) || !answered && since.elapsed() >= ANSWERS {
            self.uac_view_left(&node);
        }
    }
}

impl Peer {
    /// Vê este ecrã, pode controlá-lo, tem onde mostrar o pedido, e a chave dele foi autorizada à frente deste
    /// computador. Quem decide é o ajudante. À parte, a pessoa daqui escolheu por onde: a ligação que leva o
    /// pedido é a do controle, e se passar a outra a meio a sessão acaba.
    fn may_view(&self) -> bool {
        self.showing.is_some()
            && !self.windowed
            && !self.monitor
            && self.node.drives_me()
            && self.greeting.as_ref().is_some_and(|greeting| greeting.can.shows_uac)
            && self.trust.scope().reaches(self.links.of(Session::Control).as_deref())
            && self.trust.theirs.is_some_and(|key| gate::knows_view(&key))
    }
}
