use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::incoming::Incoming;
use super::outgoing::Outgoing;
use crate::bulk::Pace;
use crate::link::Link;

/// Ligações acabadas de que ainda se lembra: um segmento repetido só se confirma.
const REMEMBERED: usize = 512;

pub struct Flow {
    pub out: Outgoing,
    pub incoming: Incoming,
    /// Largado quando o outro lado acabou de enviar.
    pub deliver: Option<UnboundedSender<Vec<u8>>>,
    /// Há lugar para a aplicação escrever.
    pub room: Arc<Notify>,
}

pub struct State {
    pub flows: BTreeMap<u32, Flow>,
    pub paces: Vec<(Arc<Link>, Pace)>,
    /// Última ligação a enviar: revezam-se.
    pub turn: u32,
    /// As que acabaram e até onde tinham recebido.
    pub ended: VecDeque<(u32, u64)>,
    /// Próximo número deste lado.
    #[cfg_attr(not(test), expect(dead_code, reason = "os computadores ainda só atendem"))]
    pub next: u32,
}

impl State {
    pub fn new(issuer: bool) -> State {
        let next = getrandom::u32().unwrap_or(1) << 1 | u32::from(issuer);
        State { flows: BTreeMap::new(), paces: vec![], turn: 0, ended: VecDeque::new(), next }
    }

    pub fn add(&mut self, id: u32, opens: bool) -> UnboundedReceiver<Vec<u8>> {
        let (deliver, arriving) = unbounded_channel();
        self.flows.insert(id, Flow { out: Outgoing::new(opens), incoming: Incoming::default(), deliver: Some(deliver), room: Arc::default() });
        arriving
    }

    /// Larga a ligação; quem espera por ela acorda e vê que acabou.
    pub fn end(&mut self, id: u32) -> Option<Flow> {
        let flow = self.flows.remove(&id)?;
        flow.room.notify_one();
        Some(flow)
    }

    /// Acabou nos dois sentidos.
    pub fn settle(&mut self, id: u32) {
        if self.flows.get(&id).is_some_and(|flow| flow.out.done() && flow.incoming.finished) {
            let end = self.end(id).map(|mut flow| flow.incoming.ack(0).upto);
            self.ended.push_back((id, end.unwrap_or_default()));
            if self.ended.len() > REMEMBERED {
                self.ended.pop_front();
            }
        }
    }
}
