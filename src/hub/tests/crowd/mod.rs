//! Várias pessoas no mesmo computador, pela ligação verdadeira.
mod access;
mod together;

use super::*;
use crate::ipc::Ask;
use crate::wire::conn::Writer;
use crate::wire::crowd::{Crowd, Cursor, read_crowd, read_cursors};
use crate::wire::frames::{BUTTON, CROWD, CURSORS, HELLO, KEY, POINTER, VIEW, VIEW_INFO, code};
use crate::wire::messages::ViewInfo;

const LEFT: u16 = 272;

fn guest(number: u8) -> Node {
    Node {
        id: format!("{number:02x}112233-4455-6677-8899-aabbccddeeff"),
        key: format!("{number:02x}").repeat(32),
        name: format!("Nó {number}"),
        mode: "receive".into(),
        screen: true,
        ..Node::default()
    }
}

/// O que um nó recebe do computador, sem agente do outro lado.
struct Visitor {
    writer: Writer,
    frames: UnboundedReceiver<(u8, Vec<u8>)>,
    /// Largar o nó fecha também este lado da ligação.
    _reading: Task,
}

impl Visitor {
    async fn new(host: &Computer, number: u8, cursors: bool) -> Visitor {
        let (near, far) = duplex(64 << 10);
        let theirs = guest(number).secret().unwrap();
        let mine = conn::Secret { issuer: true, ..theirs.clone() };
        let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
        let ((mut from_host, writer), (reader, to_guest, ..)) = (dialed.unwrap(), accepted.unwrap());
        let medium = Medium { kind: "network", name: "Cabo".into() };
        let link = Connected { node: mine.id, reader, writer: to_guest, medium, path: "p".into(), remote: "r".into(), dialed: false, ends: None, flows: None };
        let _ = host.events.send(Event::Connected(Box::new(link)));
        let (seen, frames) = unbounded_channel();
        let _reading = Task::spawn(async move {
            while let Ok(frame) = from_host.read().await {
                let _ = seen.send(frame);
            }
        });
        let mut visitor = Visitor { writer, frames, _reading };
        visitor.send(HELLO, format!(r#"{{"name":"n","os":"linux","cursors":{cursors}}}"#).as_bytes()).await;
        visitor.send(VIEW, br#"{"width":1920,"height":1080,"fps":60,"audio":false}"#).await;
        settle().await;
        visitor
    }

    async fn send(&mut self, kind: u8, data: &[u8]) {
        // A quem não tem acordo a ligação já pode ter caído.
        let _ = self.writer.write(kind, data).await;
    }

    async fn point(&mut self, x: u16, y: u16) {
        self.send(POINTER, &[x.to_be_bytes(), y.to_be_bytes()].concat()).await;
        settle().await;
    }

    async fn click(&mut self) {
        self.send(BUTTON, &code(LEFT, true)).await;
        self.send(BUTTON, &code(LEFT, false)).await;
        settle().await;
    }

    fn all(&mut self) -> Vec<(u8, Vec<u8>)> {
        std::iter::from_fn(|| self.frames.try_recv().ok()).collect()
    }
}

fn crowd(frames: &[(u8, Vec<u8>)]) -> Option<Crowd> {
    frames.iter().rev().find(|one| one.0 == CROWD).map(|one| read_crowd(&one.1).unwrap())
}

fn places(frames: &[(u8, Vec<u8>)]) -> Vec<Cursor> {
    frames.iter().rev().find(|one| one.0 == CURSORS).map(|one| read_cursors(&one.1).unwrap()).unwrap_or_default()
}

fn problem(frames: &[(u8, Vec<u8>)]) -> String {
    frames.iter().find(|one| one.0 == VIEW_INFO).map(|one| serde_json::from_slice::<ViewInfo>(&one.1).unwrap().error).unwrap_or_default()
}

fn allow(host: &Computer, nodes: Vec<Node>, max_guests: usize) {
    let config = Config {
        name: "x".into(),
        dir: "/nonexistent".into(),
        nodes,
        stun: String::new(),
        screens: Default::default(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests,
        restore_with_pin: false,
    };
    let _ = host.events.send(Event::Ask(Ask::Config(config)));
}

async fn computer(people: u8, max_guests: usize) -> Computer {
    let host = Computer::new(guest(1), 1000.0).await;
    allow(&host, (1..=people).map(guest).collect(), max_guests);
    settle().await;
    host
}
