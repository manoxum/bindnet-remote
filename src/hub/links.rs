use super::{Event, Hub, Peer};
use crate::link::{Link, Media, Rules};
use crate::net::{Connected, interfaces};
use crate::wire::frames::{ACK, ANSWER, CHUNK, END, HELLO, LEAVE, OFFER, SHOW_MONITOR};
use crate::wire::messages::Monitor;
use crate::wire::messages::{Greeting, encode};

impl Hub {
    /// Um canal novo, já autenticado.
    pub fn connect(&mut self, new: Connected) {
        let Some(new) = self.join_lane(new) else { return };
        let Some(peer) = self.peers.values_mut().find(|peer| peer.node.secret().is_some_and(|secret| secret.id == new.node)) else { return };
        let link = Link::new(new.medium, new.path, new.remote, new.dialed);
        if !peer.links.add(link.clone()) {
            return;
        }
        let greeting = greeting(&self.name, self.size, &self.monitors, &self.bluetooth, peer, self.ready);
        link.send(HELLO, encode(&greeting));
        let (node, events) = (peer.node.id.clone(), self.events.clone());
        let (sender, receiver, of, links) = (peer.sender.clone(), peer.receiver.clone(), link.clone(), peer.links.clone());
        tokio::spawn(async move {
            let name = node.clone();
            // Os ficheiros não passam pela fila dos gestos.
            let receive = |kind, data: Vec<u8>| match kind {
                // O outro nó usou um meio que esta sessão não aceita aqui.
                _ if !links.admits(kind, &data, of.medium.kind) => {}
                ANSWER | ACK => sender.receive(kind, &data),
                OFFER | CHUNK => receiver.receive(&of, kind, &data),
                END => {
                    sender.receive(kind, &data);
                    receiver.receive(&of, kind, &data);
                }
                _ => drop(events.send(Event::Frame { node: name.clone(), kind, data })),
            };
            link.run(new.reader, new.writer, receive).await;
            let _ = events.send(Event::Closed(node));
        });
    }

    pub fn closed(&mut self, node: &str) {
        if self.peers.get(node).is_some_and(|peer| peer.links.links().is_empty()) {
            self.lose(node);
        }
        self.arrange();
    }

    /// Ficou sem ligação, ou o acordo acabou: nada pode ficar premido nem à vista.
    pub fn lose(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        if peer.phone.is_none() {
            self.pilot.forget(node);
        }
        peer.held.release().into_iter().for_each(|act| drop(self.acts.send(act)));
        (peer.entered, peer.last_gesture, peer.showing, peer.greeting) = (false, None, None, None);
        peer.offered = false;
        peer.greeted.clear();
        peer.links.watch(false);
        peer.links.respect(Rules::ALL);
        if peer.phone.is_none() {
            peer.window = None;
        }
    }

    /// Conta aos outros o que mudou neste computador.
    pub fn greet(&mut self) {
        for peer in self.peers.values_mut().filter(|peer| peer.greeting.is_some()) {
            let hello = encode(&greeting(&self.name, self.size, &self.monitors, &self.bluetooth, peer, self.ready));
            if hello != peer.greeted {
                peer.links.send(HELLO, hello.clone());
                peer.greeted = hello;
            }
        }
    }

    pub fn greeted(&mut self, node: &str, data: &[u8]) {
        let (Some(peer), Ok(greeting)) = (self.peers.get_mut(node), serde_json::from_slice::<Greeting>(data)) else { return };
        peer.links.respect(Rules { control: Media::theirs(&greeting.control_media), display: Media::theirs(&greeting.display_media) });
        peer.greeting = Some(greeting);
        peer.find();
        if peer.unsent && !peer.out_of_sight() {
            peer.unsent = false;
            peer.links.send(SHOW_MONITOR, vec![]);
        }
        self.arrange();
    }

    /// Larga o que o nó tem premido aqui.
    pub fn let_go(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node) {
            peer.entered = false;
            peer.last_gesture = None;
            peer.held.read(LEAVE, &[]).into_iter().for_each(|act| drop(self.acts.send(act)));
        }
        self.pilot.suspend(self.peers.values().any(Peer::is_controlling_me));
    }
}

fn greeting(name: &str, size: (u32, u32), monitors: &[Monitor], bluetooth: &str, peer: &Peer, ready: bool) -> Greeting {
    Greeting {
        name: name.into(),
        os: std::env::consts::OS.into(),
        width: size.0,
        height: size.1,
        accepts: peer.node.controls_me() && ready,
        addresses: interfaces::addresses(),
        bluetooth: bluetooth.into(),
        screens: if monitors.len() > 1 { monitors.to_vec() } else { vec![] },
        control_media: peer.node.rules().control.names(),
        display_media: peer.node.rules().display.names(),
        speaker: peer.node.uses_mine(),
    }
}
