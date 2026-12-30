//! Do lado onde a aplicação corre: quem mostra a janela pede para a passar a outro computador.
//! Decide-se aqui, pelos acordos daqui ou pela pessoa daqui; a imagem vai direta, e o anterior só
//! se desliga quando o novo a pede. Sem resposta ou recusado, o espelho fica onde estava.
use std::time::Duration;

use serde::Deserialize;
use tokio::time::Instant;

use crate::appwindow::consent::{self, Question};
use crate::appwindow::log::note;
use crate::appwindow::system::picture;
use crate::hub::{Event, Hub, Peer};

mod outcome;

pub const WAITING: &str = "À espera de que aceitem no computador de origem…";
pub const REFUSED: &str = "O espelho não mudou: não foi aceite no computador de origem.";
pub const NOT_LINKED: &str = "O espelho não mudou: o computador de origem não está ligado a esse destino.";
pub const OLD_TARGET: &str = "O espelho não mudou: o computador de destino precisa de um Bindnet mais novo.";
pub(super) const BUSY_TARGET: &str = "O espelho não mudou: esse computador já vê um ecrã da origem.";
const BUSY: &str = "O espelho não mudou: há outra mudança à espera de resposta.";
const SILENT: &str = "O espelho não mudou: o computador de destino não abriu a janela a tempo.";

/// Depois de recusado, o mesmo destino não volta a perguntar já: o pedido não vira insistência.
const COOLDOWN: Duration = Duration::from_secs(30);
/// Um visor que chegue depois do prazo não passa a ver o ecrã inteiro.
const LATE: Duration = Duration::from_secs(60);
const MAX_ASK: usize = 256;

#[derive(Default)]
pub(in crate::hub::appwindow) struct Moves {
    pending: Option<Move>,
    refused: Option<(String, Instant)>,
    late: Option<(String, Instant)>,
    last: u32,
}

struct Move {
    id: u32,
    from: String,
    to: String,
    window: isize,
    /// À espera da pessoa; senão, à espera de que o destino peça a imagem.
    asking: bool,
    granted: bool,
    since: Instant,
}

impl Move {
    fn expired(&self) -> bool {
        let limit = if self.asking { Duration::from_secs(consent::DEADLINE + 2) } else { crate::hub::appwindow::NEVER_ASKED };
        self.since.elapsed() > limit
    }
}

#[derive(Deserialize)]
struct Ask {
    to: String,
}

impl Hub {
    /// Há uma pergunta à vista aqui: nada vindo de fora lhe pode responder.
    pub(in crate::hub) fn asking_consent(&self) -> bool {
        self.window_share.moves.pending.as_ref().is_some_and(|pending| pending.asking)
    }

    /// O empréstimo acaba com o espelho: nada fica premido nem com direitos.
    pub(in crate::hub::appwindow) fn end_loan(&mut self, node: &str) {
        if self.peers.get_mut(node).is_some_and(|peer| std::mem::take(&mut peer.lent)) {
            self.leave_room(node);
        }
    }

    /// Só de quem está a mostrar a janela agora.
    pub(in crate::hub) fn window_move(&mut self, node: &str, data: &[u8]) {
        let Some(Some(window)) = self.window_share.origin.window_of(node) else { return };
        let ask = (data.len() <= MAX_ASK).then(|| serde_json::from_slice::<Ask>(data).ok()).flatten();
        let (Some(ask), true) = (ask, self.peers.get(node).is_some_and(|peer| peer.windowed)) else { return };
        if self.window_share.moves.pending.is_some() {
            return self.tell_mirror(node, BUSY);
        }
        let named = |peer: &Peer| peer.greeting.as_ref().is_some_and(|greeting| !greeting.boot.is_empty() && greeting.boot == ask.to);
        let found: Vec<String> = self.peers.iter().filter(|(id, peer)| *id != node && peer.connected() && named(peer)).map(|(id, _)| id.clone()).collect();
        let [to] = &found[..] else { return self.tell_mirror(node, NOT_LINKED) };
        let peer = &self.peers[to];
        let Some(can) = peer.greeting.as_ref().map(|greeting| greeting.can).filter(|can| can.windows && !peer.node.mobile) else {
            return self.tell_mirror(node, OLD_TARGET);
        };
        if peer.showing.is_some() || !self.admits(to) || self.room.crowded() {
            return self.tell_mirror(node, BUSY_TARGET);
        }
        self.window_share.moves.last = self.window_share.moves.last.wrapping_add(1);
        let id = self.window_share.moves.last;
        let wanted = Move { id, from: node.into(), to: to.clone(), window, asking: false, granted: false, since: Instant::now() };
        if self.may_receive(to) {
            return self.offer_move(wanted);
        }
        if !can.window_borrows {
            return self.tell_mirror(node, OLD_TARGET);
        }
        if self.window_share.moves.refused.as_ref().is_some_and(|(refused, at)| refused == to && at.elapsed() < COOLDOWN) {
            return self.tell_mirror(node, REFUSED);
        }
        let Some(seen) = picture(window) else { return };
        let question = Question { to: self.peers[to].node.name.clone(), from: self.peers[node].node.name.clone(), window: seen.title };
        note(&format!("pergunta-se à pessoa daqui se empresta uma janela a «{}»", question.to));
        self.window_share.moves.pending = Some(Move { asking: true, ..wanted });
        let events = self.events.clone();
        tokio::spawn(async move {
            let yes = consent::ask(question).await;
            let _ = events.send(Event::Consented { id, yes });
        });
        self.tell_mirror(node, WAITING);
    }

    pub(in crate::hub) fn consented(&mut self, id: u32, yes: bool) {
        let Some(pending) = self.window_share.moves.pending.take_if(|pending| pending.id == id && pending.asking) else { return };
        if !yes || pending.expired() {
            note("empréstimo da janela recusado, ou sem resposta");
            self.tell_mirror(&pending.from, REFUSED);
            self.window_share.moves.refused = Some((pending.to, Instant::now()));
            return;
        }
        let free = self.peers.get(&pending.to).is_some_and(|peer| peer.connected() && peer.showing.is_none());
        if !free || self.window_share.origin.window_of(&pending.from) != Some(Some(pending.window)) {
            return self.tell_mirror(&pending.from, NOT_LINKED);
        }
        note("empréstimo aceite pela pessoa daqui: só esta janela, enquanto durar o espelho");
        self.offer_move(Move { asking: false, granted: true, ..pending });
    }
}
