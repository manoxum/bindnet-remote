use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

use super::incoming::Incoming;
use super::outgoing::Outgoing;
use super::{BUFFER, BUSY, CEILING, FLOOR, NARROW, TOTAL, WINDOW};
use crate::bulk::Pace;
use crate::link::Link;

pub(super) mod memory;

use memory::{Load, Memory};

/// Ligações acabadas de que ainda se lembra: um segmento repetido só se confirma.
const REMEMBERED: usize = 512;

pub struct Flow {
    pub out: Outgoing,
    pub incoming: Incoming,
    /// Largado quando o outro lado acabou de enviar.
    pub deliver: Option<UnboundedSender<Vec<u8>>>,
    /// Há lugar para a aplicação escrever.
    pub room: Arc<Notify>,
    /// Acabou de repente: o que falta entregar já não interessa.
    pub cut: Arc<Notify>,
    /// O meio por onde veio o último segmento (`Media::bit`).
    pub by: u8,
    /// Quando chegaram dados pela última vez.
    pub moved: Option<Instant>,
}

pub struct State {
    pub flows: BTreeMap<u32, Flow>,
    pub paces: Vec<(Arc<Link>, Pace)>,
    /// Última ligação a enviar: revezam-se.
    pub turn: u32,
    /// As que acabaram e até onde tinham recebido.
    pub ended: VecDeque<(u32, u64)>,
    /// Próximo número deste lado.
    pub next: u32,
    pub memory: Memory,
}

impl State {
    pub fn new(issuer: bool) -> State {
        let next = getrandom::u32().unwrap_or(1) << 1 | u32::from(issuer);
        State { flows: BTreeMap::new(), paces: vec![], turn: 0, ended: VecDeque::new(), next, memory: Memory::new() }
    }

    pub fn add(&mut self, id: u32, opens: bool) -> UnboundedReceiver<Vec<u8>> {
        let (deliver, arriving) = unbounded_channel();
        let (out, incoming) = (Outgoing::new(opens), Incoming::default());
        self.flows.insert(id, Flow { out, incoming, deliver: Some(deliver), room: Arc::default(), cut: Arc::default(), by: 0, moved: None });
        arriving
    }

    /// Larga a ligação; quem espera por ela acorda e vê que acabou.
    pub fn end(&mut self, id: u32) -> Option<Flow> {
        let flow = self.flows.remove(&id)?;
        // O que ela guardava deixa de contar para os outros nós.
        self.load();
        self.memory.send(self.flows.values().map(|flow| flow.out.buffered()).sum());
        flow.room.notify_one();
        Some(flow)
    }

    /// O mesmo, sem esperar que a aplicação leia o que falta.
    pub fn cut(&mut self, id: u32) {
        if let Some(flow) = self.end(id) {
            flow.cut.notify_one();
        }
    }

    /// O que todas guardam à espera de a aplicação ler e quantas são, contando as dos outros nós.
    pub fn load(&self) -> Load {
        let mut mine = Load { open: self.flows.len() as u64, ..Load::default() };
        for flow in self.flows.values() {
            let held = flow.incoming.holding();
            mine.held += held;
            mine.moving += u64::from(held > 0 || flow.moved.is_some_and(|at| at.elapsed() < BUSY));
        }
        self.memory.hold(mine)
    }

    /// A janela a anunciar agora. Reparte-se o total pelas que trazem dados: prometer a cada uma a
    /// janela inteira era prometer mais do que cabe, e acabava em ligações cortadas.
    pub fn window(&self) -> u64 {
        let load = self.load();
        let least = (TOTAL / load.open.max(1)).clamp(FLOOR, NARROW);
        if load.held > TOTAL { least } else { (TOTAL / load.moving.max(1)).clamp(least, WINDOW) }
    }

    /// Guarda-se demais: acaba a ligação que mais tem, e devolve-a. Só no nó que mais guarda: os
    /// outros não pagam por ele.
    pub fn relieve(&mut self) -> Option<u32> {
        if self.load().held <= CEILING || !self.memory.heaviest() {
            return None;
        }
        let heavy = self.flows.iter().max_by_key(|(_, flow)| flow.incoming.holding()).map(|(id, _)| *id)?;
        self.cut(heavy);
        Some(heavy)
    }

    /// Esta ligação pode aceitar mais da aplicação? Há sempre um mínimo: a ligação que o tem por
    /// confirmar acorda com a confirmação dele, por isso nenhuma fica parada.
    pub fn takes(&self, id: u32) -> Option<bool> {
        let mine = self.flows.get(&id)?.out.buffered();
        Some(mine < FLOOR || mine < BUFFER && self.memory.send(self.flows.values().map(|flow| flow.out.buffered()).sum()) < TOTAL)
    }

    /// Acabou nos dois sentidos.
    pub fn settle(&mut self, id: u32) {
        if self.flows.get(&id).is_some_and(|flow| flow.out.done() && flow.incoming.finished) {
            let end = self.end(id).map(|flow| flow.incoming.upto());
            self.ended.push_back((id, end.unwrap_or_default()));
            if self.ended.len() > REMEMBERED {
                self.ended.pop_front();
            }
        }
    }
}
