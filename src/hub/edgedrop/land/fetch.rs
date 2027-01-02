//! Pedir ao computador projetado o que se tirou de lá, e passá-lo ao computador onde se largou.
use std::time::Duration;

use tokio::time::Instant;

use crate::dropzone::Spot;
use crate::hub::Hub;
use crate::hub::clipboard::Whole;
use crate::hub::edgedrop::frame::{CANCEL, SEND, message};
use crate::hub::edgedrop::note::note;
use crate::wire::frames::CARRY;

pub(super) struct Onward {
    pub from: String,
    pub batch: u32,
    pub to: String,
    /// O número que o destino espera, para o pôr onde se largou; sem ele, vai para as Transferências.
    pub carried: Option<u32>,
    pub since: Instant,
}

/// O destino desiste de esperar pela lista aos 30 s: perto disso já só se aceita nas Transferências.
const WAITED: Duration = Duration::from_secs(25);

impl Hub {
    /// Chegou inteiro. Devolve-o se era para ficar aqui.
    pub(in crate::hub) fn pass_onwards(&mut self, node: &str, whole: Whole) -> Option<Whole> {
        let Some(Onward { to, carried, since, .. }) = self.carry.shown.onward.take_if(|onward| onward.from == node && onward.batch == whole.batch) else {
            return Some(whole);
        };
        // Entretanto o acordo ou a ligação podem ter mudado: então fica nas Transferências, não se perde.
        if !self.takes_onwards(&to) {
            note("o destino já não recebe ficheiros: ficam neste computador");
            return Some(whole);
        }
        self.forward_files(node, &to, whole, carried.filter(|_| since.elapsed() < WAITED));
        None
    }

    pub(in crate::hub::edgedrop) fn tell_source(&mut self, node: &str, kind: u8, batch: u32) {
        if let Some(peer) = self.peers.get_mut(node) {
            peer.links.send(CARRY, message(kind, batch, ""));
        }
    }

    /// Largado: agora sim, pede-se ao nó. `onward`: segue para outro, com o número que ele espera.
    pub(in crate::hub::edgedrop) fn fetch(&mut self, node: &str, batch: u32, spot: Spot, onward: Option<(String, Option<u32>)>) {
        if !self.carry.land.waiting.is_empty() || self.land_refusal(node, true).is_some() {
            note("largado, mas há outro lote a meio, ou o acordo já não o deixa: nada foi enviado");
            return self.tell_source(node, CANCEL, batch);
        }
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.clip.inbound.expect(batch, false);
        self.carry.awaits(node, batch, spot);
        self.carry.shown.onward = onward.map(|(to, carried)| Onward { from: node.into(), batch, to, carried, since: Instant::now() });
        note("largado: pedem-se os ficheiros ao computador projetado");
        self.tell_source(node, SEND, batch);
    }
}
