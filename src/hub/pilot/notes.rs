//! Porque é que o rato não passa: regista-se só quando a razão muda.
use std::collections::BTreeMap;

use super::Pilot;
use crate::hub::Peer;

impl Pilot {
    pub(super) fn note_reasons(&mut self, peers: &BTreeMap<String, Peer>, may_grab: bool) {
        let mut found: Vec<String> = peers.values().filter_map(|peer| peer.unusable().map(|why| format!("{}: {why}", peer.node.name))).collect();
        if !may_grab {
            found.push("à espera de o sistema dar a permissão para este computador ser controlado".into());
        } else if self.edges.is_empty() && peers.values().any(|peer| peer.unusable().is_none()) {
            found.push("nenhum nó disponível está ao lado de um ecrã daqui na grelha".into());
        }
        let found = found.join("; ");
        if found != self.why {
            eprintln!("rato, nós indisponíveis: {}", if found.is_empty() { "nenhum" } else { &found });
            self.why = found;
        }
    }

    /// Empurrou-se uma borda e o rato não sai.
    pub(super) fn nowhere(&self) -> &'static str {
        if self.suspended { "borda atravessada, mas este computador está a ser controlado" } else { "borda atravessada sem nó desse lado" }
    }
}
