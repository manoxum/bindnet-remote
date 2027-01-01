//! Liga o centro ao sistema deste computador.
use super::screens;
use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::time::Instant;

use super::{Event, Hub, Problems, System, events, permit};
use crate::input::{self, Grab, Host, Input, Presence};
use crate::ipc::{Config, Node, Status, TunnelNode};
use crate::net::interfaces;
use crate::net::listener::{self, Entry, Secrets, cable};
use crate::screen::Casts;
use crate::screen::viewer::{Viewer, open_window};
use crate::wire::pacts;

use super::crowd::Room;
use super::pilot::Pilot;

impl Hub {
    /// Liga o centro ao rato, ao teclado e às redes deste computador.
    pub async fn start(first: Config, events: UnboundedSender<Event>) -> anyhow::Result<Hub> {
        pacts::load(&first.dir);
        crate::clipboard::files::store::clear(&first.dir);
        // Restos de ficheiros largados que um agente interrompido deixou.
        let _ = std::fs::remove_dir_all(first.dir.join("remote-drop"));
        crate::link::record_into(&first.dir);
        tokio::spawn(interfaces::watch());
        let host = Arc::new(Host::new(first.dir.clone()));
        let (acts, waiting) = unbounded_channel();
        let (shared, crowded) = watch::channel(Default::default());
        let presence = Arc::new(Presence::default());
        tokio::spawn(input::watch_person(presence.clone(), crowded, events::forward(&events, |()| Event::Person)));
        tokio::spawn(input::inject(host.clone(), waiting, presence, events::forward(&events, host_event)));
        let (grab, requests) = unbounded_channel::<Grab>();
        if let Some(mut moved) = crate::appwindow::system::start() {
            let events = events.clone();
            tokio::spawn(async move {
                while let Some(moved) = moved.recv().await {
                    let _ = events.send(Event::Window(moved));
                }
            });
        }
        // Os eventos do sistema não podem mudar de fio.
        tokio::task::spawn_local(input::capture(requests, events::forward(&events, Event::Input)));
        let (wanted, wishes) = watch::channel(None);
        tokio::spawn(permit::keep_host_open(host.clone(), wishes, events.clone()));
        let viewer = Viewer::start(events::forward(&events, Event::Viewer), open_window).await?;
        let mut hub = Hub::assemble(&first, events, System { host, acts, grab, wanted, shared }, viewer);
        hub.size = input::screen_size().await.unwrap_or_default();
        hub.monitors = screens::physical(input::monitors().await);
        hub.listen().await;
        hub.watch_outputs();
        hub.copies.tell(events::forward(&hub.events, |()| Event::ClipboardChanged));
        hub.configure(first);
        Ok(hub)
    }

    pub(super) fn assemble(first: &Config, events: UnboundedSender<Event>, system: System, viewer: Viewer) -> Hub {
        Hub {
            events,
            name: first.name.clone(),
            dir: first.dir.clone(),
            started: std::time::SystemTime::now(),
            announced: None,
            peers: BTreeMap::new(),
            lanes: BTreeMap::new(),
            deck: Default::default(),
            secrets: Secrets::default(),
            doors: Default::default(),
            stun: Arc::default(),
            casts: Casts::new(system.host.clone()),
            host: system.host,
            acts: system.acts,
            wanted: system.wanted,
            guest_at: None,
            pilot: Pilot::new(system.grab),
            room: Room::new(system.shared),
            viewer,
            devices: vec![],
            watching_adb: false,
            pending_monitor: None,
            size: (0, 0),
            monitors: vec![],
            cells: Default::default(),
            projected: Default::default(),
            ready: false,
            bluetooth: String::new(),
            sound: Default::default(),
            shared: Default::default(),
            copies: Default::default(),
            restore: super::restore::Memory::load(&first.dir),
            session: Default::default(),
            problems: Problems::default(),
            told: Status::default(),
            told_at: Instant::now(),
            window_share: Default::default(),
            blocked: Default::default(),
            uac: Default::default(),
            carry: Default::default(),
        }
    }

    /// Só estes acordos abrem canais.
    pub(super) fn trust(&self, nodes: &[Node], tunnels: &[TunnelNode]) {
        let (nodes, tunnels) = (nodes.iter().filter_map(|node| node.secret()), tunnels.iter().flat_map(|tunnel| tunnel.secrets()));
        let secrets: Vec<_> = nodes.chain(tunnels).collect();
        pacts::keep(&secrets);
        *self.secrets.lock().unwrap() = secrets;
    }

    async fn listen(&mut self) {
        let events = self.events.clone();
        let connected = move |link| drop(events.send(Event::Connected(Box::new(link))));
        match listener::bind() {
            Ok(socket) => drop(tokio::spawn(listener::serve(socket, Entry::Network, self.secrets.clone(), self.doors.clone(), connected.clone()))),
            Err(problem) => self.problems.network = format!("Os outros nós não conseguem ligar-se a este: {problem:#}"),
        }
        match cable::bind().await {
            Ok(socket) => drop(tokio::spawn(listener::serve(socket, Entry::Cable, self.secrets.clone(), self.doors.clone(), connected.clone()))),
            Err(problem) => eprintln!("o app do celular não vai chegar aqui pelo cabo USB: {problem:#}"),
        }
        #[cfg(target_os = "linux")]
        {
            self.bluetooth = crate::net::bluetooth::own_address().await;
            use crate::net::bluetooth::{CONTROL, SERVICES, serve};
            // Só cabe uma ligação de cada celular em cada serviço Bluetooth.
            tokio::spawn(serve(CONTROL, self.secrets.clone(), connected.clone()));
            tokio::spawn(serve(SERVICES, self.secrets.clone(), connected));
        }
    }
}

fn host_event(input: Input) -> Event {
    let problem = if let Input::Problem(text) = input { text } else { String::new() };
    Event::Host { ready: problem.is_empty(), problem }
}
