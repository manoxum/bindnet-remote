use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;

use crate::bulk::{Receiver, Sender};
use crate::hub::Event;
use crate::link::{Link, Set};
use crate::udp::Inbox;
use crate::wire::frames::{ACK, ANSWER, CHUNK, END, OFFER};

/// O que chega pelos canais de um nó. Os ficheiros não passam pela fila dos gestos.
pub struct Arrivals {
    pub node: String,
    pub events: UnboundedSender<Event>,
    pub sender: Arc<Sender>,
    pub receiver: Arc<Receiver>,
    pub links: Arc<Set>,
}

impl Inbox for Arrivals {
    fn receive(&self, from: &Arc<Link>, kind: u8, data: Vec<u8>) {
        match kind {
            // O outro nó usou um meio que esta sessão não aceita aqui.
            _ if !self.links.admits(kind, &data, from.medium.kind) => {}
            ANSWER | ACK => self.sender.receive(kind, &data),
            OFFER | CHUNK => self.receiver.receive(from, kind, &data),
            END => {
                self.sender.receive(kind, &data);
                self.receiver.receive(from, kind, &data);
            }
            _ => self.links.deliver(from, kind, data, |data| drop(self.events.send(Event::Frame { node: self.node.clone(), kind, data }))),
        }
    }

    fn closed(&self) {
        let _ = self.events.send(Event::Closed(self.node.clone()));
    }
}
