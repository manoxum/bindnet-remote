//! Uma tecla ou um botão premido por um nó há muito tempo: fica escrito no agent.log, sem o código.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::{Hub, Peer};

const LONG: Duration = Duration::from_secs(10);
/// De quanto em quanto tempo quem controla confirma o que tem premido.
pub const CONFIRM_EVERY: Duration = Duration::from_millis(400);
/// Sem confirmação durante este tempo a origem já não o está a mandar: três seguidas perdidas.
const LAPSE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Stuck {
    /// Desde quando cada coisa está premida; `None` depois de já assinalada.
    since: BTreeMap<(String, u16), Option<Instant>>,
    /// Quem, com coisas premidas, já na volta anterior não respondia por canal nenhum.
    deaf: BTreeSet<String>,
    /// Quando cada nó disse pela última vez que continua a premir.
    heard: BTreeMap<String, Instant>,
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

    pub(in crate::hub) fn heard(&mut self, node: &str, now: Instant) {
        self.heard.insert(node.into(), now);
    }

    /// `holding`: quem confirma e tem algo premido. Devolve quem deixou de o confirmar.
    fn lapsed(&mut self, holding: BTreeSet<String>, now: Instant) -> Vec<String> {
        self.heard.retain(|node, _| holding.contains(node));
        holding.into_iter().filter(|node| now >= *self.heard.entry(node.clone()).or_insert(now) + LAPSE).collect()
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
    /// Várias vezes por segundo: confirma o que daqui está premido nos outros e larga o que deixou
    /// de ser confirmado cá. Largar não devolve o ponteiro nem tira ninguém de cá.
    pub(in crate::hub) fn holds_tick(&mut self) {
        self.peers.values().for_each(|peer| peer.links.confirm_held());
        self.peers.values_mut().for_each(Peer::confirm_signed);
        self.uac_view_tick();
        let holding = self.peers.iter().filter(|(_, peer)| confirms(peer) && !peer.held.is_empty()).map(|(id, _)| id.clone()).collect();
        for node in self.room.stuck.lapsed(holding, Instant::now()) {
            self.let_up_all(&node, "deixou de confirmar as teclas ou os botões premidos");
        }
    }

    /// Só solta o que está premido, como se o próprio o largasse.
    fn let_up_all(&mut self, node: &str, why: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        eprintln!("gestos: {} {why}; largados", peer.node.name);
        let (draws, now) = (peer.draws_cursors(), Instant::now());
        for act in peer.held.release() {
            self.room.arbiter.act(node, draws, act, now);
        }
        self.settle_room();
    }

    /// Uma ligação calada demora a ser dada como caída e, até lá, o que ficou premido repetia-se:
    /// larga-se. Se afinal continuava premido, o HELD do canal seguinte volta a dizê-lo.
    fn release_deaf(&mut self, mut holding: BTreeSet<String>) {
        holding.retain(|node| {
            // Quem confirma tem a sua própria regra (`holds_tick`).
            let links = self.peers.get(node).filter(|peer| !confirms(peer)).map(|peer| peer.links.links()).unwrap_or_default();
            !links.is_empty() && links.iter().all(|link| link.stale())
        });
        for node in self.room.stuck.still_deaf(holding) {
            self.let_up_all(&node, "deixou de responder com teclas ou botões premidos");
        }
    }
}

fn confirms(peer: &Peer) -> bool {
    peer.greeting.as_ref().is_some_and(|greeting| greeting.can.confirms_held)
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
    fn only_what_stops_being_confirmed_lapses() {
        let (mut stuck, start, a) = (Stuck::default(), Instant::now(), || BTreeSet::from(["a".to_string()]));
        let at = |millis| start + Duration::from_millis(millis);
        assert!(stuck.lapsed(a(), at(0)).is_empty());
        for beat in 1..100 {
            stuck.heard("a", at(beat * 400));
            assert!(stuck.lapsed(a(), at(beat * 400 + 100)).is_empty(), "confirmada, por muito que dure");
        }
        assert_eq!(stuck.lapsed(a(), at(99 * 400 + 1500)), ["a"]);
        assert!(stuck.lapsed(BTreeSet::new(), at(60_000)).is_empty());
        assert!(stuck.lapsed(a(), at(60_001)).is_empty(), "uma tecla nova começa do zero");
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
