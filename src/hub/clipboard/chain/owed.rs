//! Quem espera o copiado aqui: pede-se à origem e responde-se uma só vez.
use tokio::time::{Instant, sleep};

use super::super::News;
use super::{PATIENCE, window_of};
use crate::hub::{Event, Hub};

impl Hub {
    /// `asker` pede o copiado aqui: primeiro traz-se o do nó que se está a ver.
    pub(in crate::hub) fn answer_clipboard(&mut self, asker: &str) {
        let sources = self.watched(asker);
        if sources.is_empty() {
            drop(self.copy_to(asker));
            return;
        }
        for source in sources {
            let Some(peer) = self.peers.get_mut(&source) else { continue };
            let window = window_of(peer);
            let relay = &mut peer.clip.relay;
            let waiting = !relay.owed.is_empty() && relay.asked_in == window && relay.since.is_some_and(|at| at.elapsed() < PATIENCE);
            if !waiting {
                // O que sobrou de um pedido anterior não se junta a este.
                relay.owed.clear();
            }
            if !relay.owed.iter().any(|id| id == asker) {
                relay.owed.push(asker.into());
            }
            // Já pedido há pouco: a resposta serve aos dois, e uma roda de nós não pergunta sem fim.
            if waiting {
                continue;
            }
            (relay.since, relay.asked_in) = (Some(Instant::now()), window);
            self.request_clipboard(&source);
            let events = self.events.clone();
            tokio::spawn(async move {
                sleep(PATIENCE).await;
                let _ = events.send(Event::Clip { node: source, news: News::Overdue });
            });
        }
    }

    /// Responde a quem pediu, se o acordo e a sessão dele ainda o deixarem.
    pub(super) fn settle_owed(&mut self, asker: &str, late: bool) {
        let may = self.peers.get(asker).is_some_and(|peer| peer.node.drives_me() && peer.node.syncs() && !peer.gated() && peer.connected());
        if !may || self.session.locks.held(asker) {
            return;
        }
        let Some(peer) = self.peers.get_mut(asker) else { return };
        (peer.clip.relay.reading, peer.clip.relay.late) = (true, late);
        let Some(read) = self.copy_to(asker) else { return };
        let (events, node) = (self.events.clone(), asker.to_string());
        tokio::spawn(async move {
            let _ = read.await;
            let _ = events.send(Event::Clip { node, news: News::Answered });
        });
    }
}
