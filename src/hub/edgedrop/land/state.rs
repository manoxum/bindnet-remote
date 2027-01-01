//! A referência à vista e o que se pediu ao largar.
use std::collections::BTreeSet;

use tokio::time::Instant;

use super::LIST;
use crate::dropzone::Spot;
use crate::hub::Hub;
use crate::hub::edgedrop::Carry;
use crate::hub::edgedrop::note::note;

pub(in crate::hub::edgedrop) struct Ghost {
    pub(in crate::hub::edgedrop) node: String,
    pub(in crate::hub::edgedrop) batch: u32,
    /// O botão é o daqui (o arrasto veio do computador que este controla).
    pub(in crate::hub::edgedrop) local: bool,
    pub(in crate::hub::edgedrop) since: Instant,
    /// É o esqueleto de uma janela: ao largar não há ficheiros, há uma janela por vir.
    pub(in crate::hub::edgedrop) window: bool,
}

#[derive(Default)]
pub(in crate::hub::edgedrop) struct Land {
    pub(in crate::hub::edgedrop) ghost: Option<Ghost>,
    /// Pedidos já feitos: o lote e a pasta. Outra referência largada entretanto não tira a vez à anterior.
    pub(in crate::hub::edgedrop) waiting: Vec<(String, u32, Spot, Instant)>,
    /// A miniatura que chegou (pode vir antes da referência).
    pub(in crate::hub::edgedrop) preview: Option<(String, u32, crate::preview::Preview)>,
}

impl Carry {
    /// Pediu-se este lote, para este sítio.
    pub(in crate::hub) fn awaits(&mut self, node: &str, batch: u32, spot: Spot) {
        self.land.waiting.push((node.into(), batch, spot, Instant::now()));
    }

    /// O lote que se pediu ao largar, e para que pasta vai.
    pub(in crate::hub) fn expects(&mut self, node: &str, batch: u32) -> Option<Spot> {
        let at = self.land.waiting.iter().position(|waiting| waiting.0 == node && waiting.1 == batch)?;
        Some(self.land.waiting.remove(at).2)
    }
}

impl Hub {
    /// As listas pedidas que não vieram. As de um nó que ainda manda outro lote esperam: ele manda um de cada vez.
    pub(super) fn waiting_tick(&mut self) {
        let Hub { carry, peers, .. } = self;
        let busy: BTreeSet<String> = carry
            .land
            .waiting
            .iter()
            .filter(|(node, batch, ..)| peers.get(node).is_some_and(|peer| peer.clip.inbound.holds(*batch)))
            .map(|waiting| waiting.0.clone())
            .collect();
        for node in &busy {
            if let Some(peer) = peers.get(node) {
                peer.clip.inbound.renew();
            }
        }
        carry.land.waiting.retain_mut(|(node, _, _, since)| {
            if busy.contains(node) {
                *since = Instant::now();
            }
            let keep = since.elapsed() <= LIST;
            if !keep {
                note("os ficheiros pedidos não chegaram a começar em 30 s");
            }
            keep
        });
    }
}
