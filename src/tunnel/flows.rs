use std::sync::{Arc, Mutex};

use tokio::sync::Notify;
use tokio::time::Instant;

use super::segment::{Ack, OPEN, Segment};
use super::state::State;
use super::{MAX_FLOWS, relay};
use crate::link::{Link, Media, Set};
use crate::wire::frames::{TUNNEL_ACK, TUNNEL_DATA, TUNNEL_RESET};

/// Todas as ligações até um nó.
pub struct Tunnel {
    pub links: Arc<Set>,
    /// Canais do controle do mesmo nó: enquanto os usa, o meio deles fica livre.
    pub control: Mutex<Option<Arc<Set>>>,
    pub(super) issuer: bool,
    /// Único sítio a que o outro lado chega.
    target: relay::Target,
    /// Há outro caminho para os serviços (o gateway): não vale a pena esperar muito por este.
    pub(super) elsewhere: bool,
    pub(super) state: Mutex<State>,
    pub(super) wake: Arc<Notify>,
}

impl Tunnel {
    pub fn new(issuer: bool, target: impl Into<relay::Target>) -> Arc<Tunnel> {
        Tunnel::with(issuer, target.into(), false)
    }

    /// Entre computadores, que têm o gateway quando este caminho falha.
    pub fn between_computers(issuer: bool, target: impl Into<relay::Target>) -> Arc<Tunnel> {
        Tunnel::with(issuer, target.into(), true)
    }

    fn with(issuer: bool, target: relay::Target, elsewhere: bool) -> Arc<Tunnel> {
        let state = State::new(issuer);
        let (wake, state) = (state.memory.wake(), Mutex::new(state));
        Arc::new(Tunnel { links: Set::new(issuer), control: Mutex::default(), issuer, target, elsewhere, state, wake })
    }

    pub fn receive(self: &Arc<Self>, from: &Link, kind: u8, data: Vec<u8>) {
        match kind {
            TUNNEL_DATA => {
                if let Some((id, segment)) = Segment::decode(data) {
                    self.segment(from, id, segment);
                }
            }
            TUNNEL_ACK => {
                if let Some((id, ack)) = Ack::decode(&data) {
                    self.acked(id, ack);
                }
            }
            TUNNEL_RESET => {
                if let Some(id) = data.first_chunk().map(|id| u32::from_be_bytes(*id)) {
                    self.state.lock().unwrap().cut(id);
                }
            }
            _ => {}
        }
    }

    fn segment(self: &Arc<Self>, from: &Link, id: u32, segment: Segment) {
        let mut state = self.state.lock().unwrap();
        if !state.flows.contains_key(&id) {
            if let Some((_, end)) = state.ended.iter().find(|(ended, _)| *ended == id) {
                return from.send_bulk(TUNNEL_ACK, Ack { echo: segment.offset, upto: *end, limit: *end }.encode(id));
            }
            let theirs = (id & 1 == 1) != self.issuer;
            if segment.flags & OPEN == 0 || !theirs || state.flows.len() >= MAX_FLOWS {
                return from.send_bulk(TUNNEL_RESET, id.to_be_bytes().to_vec());
            }
            let arriving = state.add(id, false);
            tokio::spawn(relay::serve(self.clone(), id, self.target, arriving));
        }
        if let Some(heavy) = state.relieve() {
            from.send_bulk(TUNNEL_RESET, heavy.to_be_bytes().to_vec());
        }
        let Some(flow) = state.flows.get_mut(&id) else { return };
        flow.by = Media::bit(from.medium.kind);
        flow.moved = if segment.data.is_empty() { flow.moved } else { Some(Instant::now()) };
        let window = state.window();
        let Some(flow) = state.flows.get_mut(&id) else { return };
        let offset = segment.offset;
        let Some(ready) = flow.incoming.accept(segment) else { return };
        if let Some(deliver) = &flow.deliver {
            ready.into_iter().for_each(|data| drop(deliver.send(data)));
        }
        if flow.incoming.finished {
            flow.deliver = None;
        }
        // Pelo mesmo canal: se ele cair com a confirmação, quem enviou repete.
        from.send_bulk(TUNNEL_ACK, flow.incoming.ack(offset, window).encode(id));
        state.settle(id);
    }

    fn acked(&self, id: u32, ack: Ack) {
        let mut state = self.state.lock().unwrap();
        let State { flows, paces, .. } = &mut *state;
        let Some(flow) = flows.get_mut(&id) else { return };
        for flight in flow.out.acked(ack) {
            if let Some((link, pace)) = paces.iter_mut().find(|(link, _)| Arc::ptr_eq(link, &flight.link)) {
                pace.acked(flight.shared, flight.segment.data.len(), flight.sent, link.base());
            }
        }
        flow.room.notify_one();
        self.wake.notify_one();
        state.settle(id);
    }

    /// Entrega à ligação o que a aplicação escreveu; `false` se ela já acabou.
    pub async fn write(&self, id: u32, data: Vec<u8>) -> bool {
        loop {
            let room = {
                let mut state = self.state.lock().unwrap();
                let Some(takes) = state.takes(id) else { return false };
                let Some(flow) = state.flows.get_mut(&id) else { return false };
                if takes {
                    flow.out.push(data);
                    self.wake.notify_one();
                    return true;
                }
                flow.room.clone()
            };
            room.notified().await;
        }
    }

    /// A aplicação leu: a janela do outro lado volta a abrir.
    pub fn consumed(&self, id: u32, size: usize) {
        let mut state = self.state.lock().unwrap();
        let window = state.window();
        let Some(flow) = state.flows.get_mut(&id) else { return };
        if flow.incoming.consume(size, window) {
            // Sem segmento a confirmar: só anuncia a janela.
            let ack = flow.incoming.ack(u64::MAX, window).encode(id);
            if let Some(route) = self.links.spare(None).into_iter().next() {
                route.link.send_bulk(TUNNEL_ACK, ack);
            }
        }
    }

    pub(super) fn reset(&self, id: u32) {
        let known = self.state.lock().unwrap().end(id).is_some();
        if let Some(route) = self.links.spare(None).into_iter().next().filter(|_| known) {
            route.link.send_bulk(TUNNEL_RESET, id.to_be_bytes().to_vec());
        }
    }
}
