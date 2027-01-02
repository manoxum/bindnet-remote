//! Levar o arrasto por um computador até outro: o que se larga na janela que mostra um nó é para
//! esse nó, e o que passa por um vizinho segue com o rato para o computador seguinte.
use std::path::PathBuf;

use tokio::time::Instant;

use super::window::Load;
use crate::dropzone::Aim;
use crate::hub::edgedrop::frame::{CANCEL, message};
use crate::hub::edgedrop::note::note;
use crate::hub::{Hub, Peer};
use crate::preview::Source;
use crate::wire::frames::CARRY;

impl Peer {
    /// O interruptor dos ficheiros está ligado cá e lá; um nó antigo não diz como o tem.
    pub(in crate::hub::edgedrop) fn accepts_files(&self) -> bool {
        self.node.clipboard_files && self.greeting.as_ref().and_then(|greeting| greeting.takes_files) != Some(false)
    }
}

impl Hub {
    /// O computador que se vê na janela onde o rato daqui largou, se aceitar os ficheiros. Dois com o
    /// mesmo nome não se distinguem pelo título: aí não se escolhe nenhum.
    pub(in crate::hub::edgedrop) fn seen_through(&self, aim: &Aim) -> Option<String> {
        let name = aim.shows.as_ref().filter(|_| aim.local)?;
        let mut shown = self.peers.values().filter(|peer| peer.window.is_some() && peer.node.name == *name);
        let peer = shown.next().filter(|_| shown.next().is_none())?;
        let may = peer.node.is_mine_to_control() && peer.takes_drops() && peer.accepts_files();
        may.then(|| peer.node.id.clone())
    }

    /// Em cima da janela que mostra outro computador, o destino é ele: um segundo arrasto, com o botão
    /// injetado, falhava mal o rato mexesse, e do outro lado ainda havia que o aceitar. Devolve os
    /// ficheiros se não for o caso.
    pub(in crate::hub::edgedrop) fn through_window(&mut self, aim: &Aim, paths: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
        let Some(there) = self.seen_through(aim).filter(|_| !paths.is_empty()) else { return Some(paths) };
        note("largado na janela que mostra outro computador: segue direto para as Transferências dele");
        self.throw_files(&there, paths);
        None
    }

    /// O rato daqui passou do vizinho para outro computador, com ficheiros na mão: a referência vai
    /// atrás. `false`: esse computador não a recebe, ou é uma janela.
    pub(super) fn offer_onwards(&mut self, to: &str) -> bool {
        let takes = self.takes_onwards(to);
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| takes && offer.carried && !offer.released) else { return false };
        let first = match &offer.load {
            Load::Files(paths) => paths.first().cloned(),
            Load::Beyond { .. } => None,
            Load::Window(..) => return false,
        };
        let before = message(CANCEL, offer.batch, "");
        // Número novo: o que ainda vier do vizinho não conta.
        offer.batch = getrandom::u32().unwrap_or_default();
        let from = std::mem::replace(&mut offer.node, to.into());
        offer.since = Instant::now();
        let (batch, asked, missing) = (offer.batch, offer.crossing(), offer.preview.is_none());
        if let Some(peer) = self.peers.get_mut(&from) {
            peer.drive(CARRY, before);
        }
        if let Some(peer) = self.peers.get_mut(to) {
            peer.drive(CARRY, asked);
        }
        note("o rato seguiu para outro computador com o botão premido: a referência vai com ele");
        if missing {
            self.make_preview(to, batch, first.map(Source::File));
        }
        self.send_ways();
        self.send_preview();
        true
    }
}
