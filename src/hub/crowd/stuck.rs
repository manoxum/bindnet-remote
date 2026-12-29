//! Uma tecla ou um botão premido por um nó há muito tempo: fica escrito no agent.log, sem o código.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::Hub;

const LONG: Duration = Duration::from_secs(10);

/// Desde quando cada coisa está premida; `None` depois de já assinalada.
#[derive(Default)]
pub struct Stuck(BTreeMap<(String, u16), Option<Instant>>);

impl Stuck {
    /// `held`: o que está premido agora. Devolve quem passou o limite, uma só vez por tecla.
    fn look(&mut self, held: BTreeSet<(String, u16)>, now: Instant) -> BTreeSet<String> {
        self.0.retain(|key, _| held.contains(key));
        let mut late = BTreeSet::new();
        for key in held {
            let since = self.0.entry(key.clone()).or_insert(Some(now));
            if since.is_some_and(|since| now >= since + LONG) {
                *since = None;
                late.insert(key.0);
            }
        }
        late
    }
}

impl Hub {
    /// De segundo a segundo, fora do caminho dos gestos.
    pub(in crate::hub) fn note_stuck(&mut self) {
        let guests = self.room.arbiter.guests.iter();
        let held = guests.flat_map(|(node, guest)| guest.pressed.iter().map(move |&code| (node.clone(), code))).collect();
        for node in self.room.stuck.look(held, Instant::now()) {
            let name = self.peers.get(&node).map_or("?", |peer| peer.node.name.as_str());
            eprintln!("gestos: uma tecla ou um botão de {name} está premido há mais de {} s", LONG.as_secs());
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
}
