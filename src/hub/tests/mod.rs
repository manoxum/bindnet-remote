use std::time::Duration;

use tokio::io::duplex;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::sleep;

use super::*;
use crate::input::Input;
use crate::input::edge::Area;
use crate::ipc::Node;
use crate::link::Medium;
use crate::net::Connected;
use crate::wire::conn::{self, NETWORK};
use crate::wire::frames::Side;

/// Um computador inteiro, exceto o rato e o teclado verdadeiros.
pub(super) struct Computer {
    pub(super) events: UnboundedSender<Event>,
    acts: UnboundedReceiver<Act>,
    grabs: UnboundedReceiver<Grab>,
    node: Node,
    /// «Repor a sessão» ligado, mantido entre mudanças de configuração.
    pub(super) restore: bool,
}

mod agreement;
mod appwindow;
mod below;
mod blocked;
mod chain;
mod clipboard;
mod control;
mod crowd;
mod debug;
mod delay;
mod direct;
mod drop;
mod edgedrop;
mod held;
mod monitor;
mod phone;
mod restore;
mod resume;
mod session;
mod stop;
mod unlock;
mod unseat;
mod usage;

pub(super) const ID: &str = "00112233-4455-6677-8899-aabbccddeeff";

impl Computer {
    pub(super) async fn new(node: Node, width: f64) -> Computer {
        let (events, waiting) = unbounded_channel();
        let (acts, did) = unbounded_channel();
        let (grab, grabs) = unbounded_channel();
        let host = Arc::new(Host::new("/nonexistent".into()));
        let config = Config {
            name: node.name.clone(),
            dir: "/nonexistent".into(),
            nodes: vec![node.clone()],
            stun: String::new(),
            screens: Default::default(),
            sound: Default::default(),
            tunnels: vec![],
            max_guests: 0,
            restore_with_pin: false,
        };
        let viewer = Viewer::start(events::forward(&events, Event::Viewer), |_| Ok(())).await.unwrap();
        let mut hub = Hub::assemble(
            &config,
            events.clone(),
            System { host, acts, grab, wanted: watch::channel(None).0, shared: watch::channel(Default::default()).0 },
            viewer,
        );
        (hub.size, hub.ready) = ((width as u32, 1000), true);
        hub.pilot.area = Some(Area { x: 0.0, y: 0.0, width, height: 1000.0 });
        hub.casts = Casts::blank(hub.host.clone());
        hub.configure(config);
        tokio::spawn(hub.run(waiting));
        Computer { events, acts: did, grabs, node, restore: false }
    }

    pub(super) fn input(&self, input: Input) {
        let _ = self.events.send(Event::Input(input));
    }

    pub(super) fn change(&mut self, change: impl FnOnce(&mut Node)) {
        change(&mut self.node);
        let config = Config {
            name: "x".into(),
            dir: "/nonexistent".into(),
            nodes: vec![self.node.clone()],
            stun: String::new(),
            screens: Default::default(),
            sound: Default::default(),
            tunnels: vec![],
            max_guests: 0,
            restore_with_pin: self.restore,
        };
        let _ = self.events.send(Event::Ask(crate::ipc::Ask::Config(config)));
    }

    pub(super) fn did(&mut self) -> Vec<Act> {
        std::iter::from_fn(|| self.acts.try_recv().ok()).collect()
    }

    pub(super) fn grabbed(&mut self) -> Vec<Grab> {
        std::iter::from_fn(|| self.grabs.try_recv().ok()).collect()
    }
}

/// `a` controla `b`, que fica à direita.
pub(super) async fn pair(mode: (&str, &str)) -> (Computer, Computer) {
    let (a, b) = computers(mode).await;
    connect(&a, &b).await;
    (a, b)
}

/// Os dois de `pair`, ainda sem canal entre eles.
pub(super) async fn computers(mode: (&str, &str)) -> (Computer, Computer) {
    let node = |mode: &str, issuer| Node {
        id: ID.into(),
        key: agreement::key(),
        name: "nó".into(),
        mode: mode.into(),
        issuer,
        clipboard: true,
        clipboard_files: true,
        ..Node::default()
    };
    let a = Computer::new(Node { enabled: true, side: "right".into(), ..node(mode.0, true) }, 2000.0).await;
    let b = Computer::new(node(mode.1, false), 1000.0).await;
    (a, b)
}

pub(super) async fn connect(a: &Computer, b: &Computer) {
    connect_by(a, b, "network").await;
}

pub(super) async fn connect_by(a: &Computer, b: &Computer, kind: &'static str) {
    let (near, far) = duplex(64 << 10);
    let (mine, theirs) = (a.node.secret().unwrap(), b.node.secret().unwrap());
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
    let ((ar, aw), (br, bw, ..)) = (dialed.unwrap(), accepted.unwrap());
    let link = |reader, writer, dialed| {
        let medium = Medium { kind, name: "Cabo".into() };
        Event::Connected(Box::new(Connected { node: mine.id, reader, writer, medium, path: "p".into(), remote: "r".into(), dialed, ends: None, flows: None }))
    };
    let _ = (a.events.send(link(ar, aw, true)), b.events.send(link(br, bw, false)));
    settle().await;
}

pub(super) async fn settle() {
    sleep(Duration::from_millis(50)).await;
}
