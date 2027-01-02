//! O que atravessa por referência: ficheiros, ou o esqueleto de uma janela.
use std::path::PathBuf;

use tokio::time::Instant;

use super::Offer;
use crate::dropzone;
use crate::hub::Hub;
use crate::hub::edgedrop::frame::{CANCEL, GHOST, message, window_message};
use crate::preview::Source;
use crate::wire::frames::CARRY;

pub(in crate::hub::edgedrop) enum Load {
    Files(Vec<PathBuf>),
    /// A janela e o tamanho dela em milésimos do ecrã.
    Window(isize, (u16, u16)),
    /// Apanhados noutro computador, que este mostra num monitor: o lote é o de lá.
    Beyond {
        from: String,
        batch: u32,
    },
}

impl Load {
    pub fn comes_from(&self, node: &str, lot: Option<u32>) -> bool {
        matches!(self, Load::Beyond { from, batch } if from == node && lot.is_none_or(|lot| lot == *batch))
    }
}

impl Offer {
    /// O pedido de referência que vai quando o rato passa.
    pub(super) fn crossing(&self) -> Vec<u8> {
        match self.load {
            Load::Files(_) | Load::Beyond { .. } => message(GHOST, self.batch, &self.label),
            Load::Window(_, size) => window_message(false, self.batch, size, &self.label),
        }
    }
}

impl Hub {
    /// O acordo e a ligação ainda cobrem o que se oferece.
    pub(super) fn covers(&self, offer: &Offer) -> bool {
        match offer.load {
            Load::Files(_) => self.takes_files(&offer.node),
            Load::Beyond { ref from, .. } => self.takes_files(&offer.node) && self.takes_files(from),
            Load::Window(..) => self.may_receive(&offer.node),
        }
    }

    fn takes_files(&self, node: &str) -> bool {
        self.peers.get(node).is_some_and(|peer| peer.node.clipboard_files)
    }

    /// Acabou sem se pedir nada: quem tem o arrasto apanhado esquece-o.
    pub(super) fn leave_source(&mut self, load: &Load) {
        if let Load::Beyond { from, batch } = load {
            self.tell_source(from, CANCEL, *batch);
        }
    }

    /// O arrasto de uma janela já foi aceite: segue o caminho da referência. `theirs`: levava-a o
    /// rato do outro, que volta para casa com o esqueleto.
    pub(in crate::hub) fn offer_window(&mut self, node: String, window: isize, size: (u16, u16), title: String, theirs: bool) -> bool {
        if self.carry.offer.is_some() || self.carry.out.is_some() {
            return false;
        }
        let Some(peer) = self.peers.get_mut(&node) else { return false };
        let batch = getrandom::u32().unwrap_or_default();
        if theirs {
            peer.links.send(CARRY, window_message(true, batch, size, &title));
        }
        // Mesmo levada pelo rato do outro: a empurrar a borda já não se abre uma faixa de ficheiros.
        dropzone::carrying(true);
        let load = Load::Window(window, size);
        self.make_preview(&node, batch, Some(Source::Window(window)));
        self.carry.offer = Some(Offer {
            node,
            batch,
            load,
            label: title,
            shown: theirs,
            carried: !theirs,
            released: false,
            home: false,
            since: Instant::now(),
            preview: None,
        });
        true
    }
}
