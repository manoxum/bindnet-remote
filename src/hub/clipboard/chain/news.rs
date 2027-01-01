//! O que acontece à espera: a origem respondeu, calou-se, ou a leitura para quem pediu acabou.
use super::super::{ASKED, News};
use super::{PATIENCE, window_of};
use crate::hub::Hub;

impl Hub {
    /// Para quando o que veio de um nó já está copiado aqui.
    pub(in crate::hub::clipboard) fn written(&self, node: &str) -> impl FnOnce() + Send + 'static {
        let (events, node) = (self.events.clone(), node.to_string());
        move || drop(events.send(crate::hub::Event::Clip { node, news: News::Written }))
    }

    /// `true`: era uma notícia da cadeia.
    pub(in crate::hub::clipboard) fn chain_news(&mut self, node: &str, news: &News) -> bool {
        match news {
            News::Overdue => self.overdue(node),
            News::Written => {
                self.shared.written();
                self.arrived_from(node);
            }
            News::Answered => self.answered_to(node),
            _ => return false,
        }
        true
    }

    /// A origem calou-se. Os que esperam ficam: se a resposta ainda vier e nada se lhes mandou, chega-lhes.
    fn overdue(&mut self, source: &str) {
        let Some(peer) = self.peers.get_mut(source) else { return };
        let window = window_of(peer);
        let relay = &mut peer.clip.relay;
        // O temporizador de um pedido anterior não salda o novo.
        let Some(age) = relay.since.map(|at| at.elapsed()).filter(|age| *age >= PATIENCE) else { return };
        if age >= ASKED || relay.asked_in != window {
            (relay.since, relay.owed) = (None, vec![]);
            return;
        }
        relay.owed.clone().iter().for_each(|asker| self.settle_owed(asker, false));
    }

    fn arrived_from(&mut self, source: &str) {
        let Some(peer) = self.peers.get_mut(source) else { return };
        let (window, drives) = (window_of(peer), peer.node.drives_me());
        let relay = &mut peer.clip.relay;
        let age = relay.since.take().map(|at| at.elapsed()).filter(|age| *age < ASKED && relay.asked_in == window);
        if age.is_none() {
            relay.owed.clear();
        }
        let late = age.is_some_and(|age| age >= PATIENCE);
        let mut ready = vec![];
        for asker in relay.owed.clone() {
            match self.peers.get_mut(&asker) {
                // Só depois de se saber se a leitura em curso lhe mandou alguma coisa.
                Some(peer) if peer.clip.relay.reading => peer.clip.relay.again = true,
                _ => ready.push(asker),
            }
        }
        if let Some(peer) = self.peers.get_mut(source) {
            peer.clip.relay.owed.retain(|id| !ready.contains(id));
        }
        // De quem usa este computador: segue para a janela que está em foco.
        let onward = if drives { self.watched(source) } else { vec![] };
        ready.iter().for_each(|asker| self.settle_owed(asker, late));
        onward.iter().filter(|id| !ready.contains(id)).for_each(|id| drop(self.copy_to(id)));
    }

    fn answered_to(&mut self, asker: &str) {
        let Some(peer) = self.peers.get_mut(asker) else { return };
        let relay = &mut peer.clip.relay;
        relay.reading = false;
        let again = std::mem::take(&mut relay.again);
        // Fora de prazo ele pode tê-lo recusado: não se conta como entregue e repete-se no próximo pedido.
        if std::mem::take(&mut relay.late) {
            peer.clip.text.clear();
        }
        if again && self.peers.values().any(|peer| peer.clip.relay.owed.iter().any(|id| id == asker)) {
            self.paid(asker);
            self.settle_owed(asker, true);
        }
    }
}
