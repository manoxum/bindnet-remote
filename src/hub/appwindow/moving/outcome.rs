//! O desfecho de um pedido de mudança: o destino abre, pede a imagem e só então o anterior sai;
//! ou desfaz-se, e o espelho fica onde estava.
use tokio::time::Instant;

use super::{LATE, Move, REFUSED, SILENT};
use crate::appwindow::log::note;
use crate::appwindow::protocol::Open;
use crate::appwindow::system::{Mark, picture};
use crate::hub::{Hub, Peer};
use crate::wire::frames::{VIEW_INFO, WINDOW_OPEN};
use crate::wire::messages::{ViewInfo, encode};

impl Hub {
    /// O destino é chamado a abrir o visor; o anterior continua a ver até ele pedir a imagem.
    pub(super) fn offer_move(&mut self, mut pending: Move) {
        let Some(seen) = picture(pending.window) else { return };
        let open = Open { width: seen.width, height: seen.height, title: seen.title, granted: pending.granted };
        self.peers[&pending.to].links.send(WINDOW_OPEN, open.encode());
        pending.since = Instant::now();
        self.window_share.moves.pending = Some(pending);
    }

    /// O destino pediu a imagem: agora muda. `true`: chegou fora de prazo e não se lhe mostra nada.
    pub(in crate::hub) fn move_view(&mut self, node: &str) -> bool {
        if self.window_share.moves.late.as_ref().is_some_and(|(late, at)| late == node && at.elapsed() < LATE) {
            self.shut_viewer(node);
            return true;
        }
        let Some(pending) = self.window_share.moves.pending.take_if(|pending| pending.to == node && !pending.asking) else { return false };
        if self.window_share.origin.window_of(&pending.from) != Some(Some(pending.window)) || pending.expired() {
            self.shut_viewer(node);
            return true;
        }
        self.release_window(&pending.from);
        self.let_go(&pending.from);
        self.end_loan(&pending.from);
        if let Some(previous) = self.peers.get_mut(&pending.from) {
            (previous.windowed, previous.showing) = (false, None);
            previous.links.watch(previous.window.is_some());
        }
        self.shut_viewer(&pending.from);
        self.window_share.origin.switch(&pending.from, node);
        let Some(peer) = self.peers.get_mut(node) else { return true };
        peer.lent = pending.granted;
        if let Some(shared) = &mut self.window_share.shared {
            (shared.since, shared.asked, shared._mark) = (Instant::now(), None, Mark::new(pending.window, &peer.node.name));
        }
        note(&format!("o espelho passou para «{}»", peer.node.name));
        false
    }

    fn shut_viewer(&self, node: &str) {
        if let Some(peer) = self.peers.get(node) {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { close: true, ..ViewInfo::default() }));
        }
    }

    /// Um aviso na janela de quem mostra, que sai sozinho.
    pub(super) fn tell_mirror(&self, node: &str, text: &str) {
        if let Some(peer) = self.peers.get(node) {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { error: text.into(), gone: 10, ..ViewInfo::default() }));
        }
    }

    /// A janela, quem a mostra ou o destino já não estão, ou passou o prazo: a mudança desfaz-se.
    pub(in crate::hub::appwindow) fn check_move(&mut self) {
        let Some(pending) = &self.window_share.moves.pending else { return };
        let stands = self.window_share.origin.window_of(&pending.from) == Some(Some(pending.window));
        let there = self.peers.get(&pending.to).is_some_and(Peer::connected);
        if !stands || !there || pending.expired() {
            self.cancel_move();
        }
    }

    pub(in crate::hub::appwindow) fn drop_move_of(&mut self, node: &str) {
        if self.window_share.moves.pending.as_ref().is_some_and(|pending| pending.to == node || pending.from == node) {
            self.cancel_move();
        }
    }

    fn cancel_move(&mut self) {
        let Some(pending) = self.window_share.moves.pending.take() else { return };
        note("mudança do espelho desfeita (sem resposta, ou deixou de ser possível)");
        self.tell_mirror(&pending.from, if pending.asking { REFUSED } else { SILENT });
        if !pending.asking {
            self.shut_viewer(&pending.to);
            self.window_share.moves.late = Some((pending.to, Instant::now()));
        }
    }
}
