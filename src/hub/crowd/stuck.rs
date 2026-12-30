//! Uma tecla ou um botão premido por um nó há muito tempo: fica escrito no agent.log, sem o código.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::Hub;

const LONG: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Stuck {
    /// Desde quando cada coisa está premida; `None` depois de já assinalada.
    since: BTreeMap<(String, u16), Option<Instant>>,
    /// Quem, com coisas premidas, já na volta anterior não respondia por canal nenhum.
    deaf: BTreeSet<String>,
}

impl Stuck {
    /// `held`: o que está premido agora. Devolve quem passou o limite, uma só vez por tecla.
    fn look(&mut self, held: BTreeSet<(String, u16)>, now: Instant) -> BTreeSet<String> {
        self.since.retain(|key, _| held.contains(key));
        let mut late = BTreeSet::new();
        for key in held {
            let since = self.since.entry(key.clone()).or_insert(Some(now));
            if since.is_some_and(|since| now >= since + LONG) {
                *since = None;
                late.insert(key.0);
            }
        }
        late
    }

    /// `silent`: quem agora não responde. Devolve quem já não respondia na volta anterior.
    fn still_deaf(&mut self, silent: BTreeSet<String>) -> Vec<String> {
        let twice = silent.intersection(&self.deaf).cloned().collect();
        self.deaf = silent;
        twice
    }
}

impl Hub {
    /// De segundo a segundo, fora do caminho dos gestos.
    pub(in crate::hub) fn note_stuck(&mut self) {
        let guests = self.room.arbiter.guests.iter();
        let held: BTreeSet<_> = guests.flat_map(|(node, guest)| guest.pressed.iter().map(move |&code| (node.clone(), code))).collect();
        self.release_deaf(held.iter().map(|(node, _)| node.clone()).collect());
        for node in self.room.stuck.look(held, Instant::now()) {
            let name = self.peers.get(&node).map_or("?", |peer| peer.node.name.as_str());
            eprintln!("gestos: uma tecla ou um botão de {name} está premido há mais de {} s", LONG.as_secs());
        }
    }
}

impl Hub {
    /// Uma ligação calada demora a ser dada como caída e, até lá, o que ficou premido repetia-se:
    /// larga-se. Se afinal continuava premido, o HELD do canal seguinte volta a dizê-lo.
    fn release_deaf(&mut self, mut holding: BTreeSet<String>) {
        holding.retain(|node| {
            let links = self.peers.get(node).map(|peer| peer.links.links()).unwrap_or_default();
            !links.is_empty() && links.iter().all(|link| link.stale())
        });
        for node in self.room.stuck.still_deaf(holding) {
            let Some(peer) = self.peers.get_mut(&node) else { continue };
            eprintln!("gestos: {} deixou de responder com teclas ou botões premidos; largados", peer.node.name);
            peer.held.release();
            self.room.arbiter.leave(&node);
            self.settle_room();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_it_once_and_forgets_on_release() {
        let (mut stuck, start) = (Stuck::default(), Instant::now());
        let held = || BTreeSet::from([("a".to_string(), 30)]);
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(stuck.look(held(), at(0)).is_empty());
        assert!(stuck.look(held(), at(9)).is_empty());
        assert_eq!(stuck.look(held(), at(10)).len(), 1);
        assert!(stuck.look(held(), at(30)).is_empty());
        assert!(stuck.look(BTreeSet::new(), at(31)).is_empty());
        assert!(stuck.look(held(), at(32)).is_empty());
    }

    #[test]
    fn only_silence_seen_twice_counts() {
        let (mut stuck, a) = (Stuck::default(), || BTreeSet::from(["a".to_string()]));
        assert!(stuck.still_deaf(a()).is_empty());
        assert!(stuck.still_deaf(BTreeSet::new()).is_empty(), "voltou a responder");
        assert!(stuck.still_deaf(a()).is_empty());
        assert_eq!(stuck.still_deaf(a()), ["a"]);
    }
}
