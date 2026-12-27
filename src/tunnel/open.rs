//! O lado de quem pede: abre ligações aos serviços do outro nó.
use std::sync::Arc;

use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedReceiver;

use super::{MAX_FLOWS, Tunnel};

impl Tunnel {
    /// Começa uma ligação, se há por onde e ainda cabe; senão quem pede segue já por outro caminho.
    pub fn enter(&self) -> Option<(u32, UnboundedReceiver<Vec<u8>>)> {
        let room = self.state.lock().unwrap().flows.len() < MAX_FLOWS;
        (room && self.answers()).then(|| self.open())
    }

    /// Começa uma ligação ao serviço do outro lado.
    pub(super) fn open(&self) -> (u32, UnboundedReceiver<Vec<u8>>) {
        let mut state = self.state.lock().unwrap();
        let id = state.next;
        // O último bit diz quem abriu: os dois lados nunca escolhem o mesmo número.
        state.next = state.next.wrapping_add(2);
        (id, state.add(id, true))
    }

    /// Uma ligação já aberta dos dois lados, sem serviço por trás.
    #[cfg(test)]
    pub fn join(&self, id: u32) -> UnboundedReceiver<Vec<u8>> {
        self.state.lock().unwrap().add(id, false)
    }

    /// Algum canal responde agora.
    pub(super) fn answers(&self) -> bool {
        self.links.links().iter().any(|link| !link.stale())
    }

    pub(super) fn in_use(&self) -> bool {
        !self.state.lock().unwrap().flows.is_empty()
    }

    /// A aplicação não envia mais.
    pub(super) fn finish(&self, id: u32) {
        if let Some(flow) = self.state.lock().unwrap().flows.get_mut(&id) {
            flow.out.finish();
        }
        self.wake.notify_one();
    }

    pub(super) fn cut_of(&self, id: u32) -> Option<Arc<Notify>> {
        self.state.lock().unwrap().flows.get(&id).map(|flow| flow.cut.clone())
    }

    /// Por que meios chegam agora as ligações do outro nó (`Media::bit` de cada uma).
    pub fn arriving_by(&self) -> u8 {
        let state = self.state.lock().unwrap();
        state.flows.iter().filter(|(id, _)| (*id & 1 == 1) != self.issuer).fold(0, |all, (_, flow)| all | flow.by)
    }

    /// O outro nó tem agora ligações abertas aos serviços deste computador.
    pub fn serves(&self) -> bool {
        self.state.lock().unwrap().flows.keys().any(|id| (id & 1 == 1) != self.issuer)
    }
}
