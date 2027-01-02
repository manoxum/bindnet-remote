//! O centro do agente: uma só fila de acontecimentos decide quem controla quem.
mod appwindow;
mod blocked;
mod cards;
mod clipboard;
mod crowd;
mod debug;
pub use debug::{DebugAsk, DebugStatus};
mod diagnosis;
mod edgedrop;
mod end_all;
mod events;
mod files;
mod guest;
mod lanes;
mod links;
mod peer;
mod permit;
mod phones;
mod pilot;
mod restore;
pub mod resume;
mod retry;
mod screens;
mod session;
mod sound;
mod start;
mod status;
#[cfg(test)]
mod tests;
pub mod uac;
mod unlock;
mod unmirror;
mod usage;
mod windows;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::input::Watching;
use crate::input::{Act, Grab, Host};
use crate::ipc::{Cells, Config, Status};
use crate::net::listener::Secrets;
use crate::phone::{Device, adb};
use crate::screen::Casts;
use crate::screen::viewer::Viewer;
use crate::tunnel::entrance::Doors;
use crate::wire::messages::Monitor;

use crowd::Room;
pub use events::Event;
use lanes::Lane;
use peer::Peer;
pub use peer::Task;
use pilot::Pilot;

pub struct Hub {
    pub events: UnboundedSender<Event>,
    name: String,
    dir: PathBuf,
    /// Um anúncio de atualização só conta se for posterior a isto, e cada um só uma vez.
    started: std::time::SystemTime,
    announced: Option<std::time::SystemTime>,
    peers: BTreeMap<String, Peer>,
    lanes: BTreeMap<String, Lane>,
    deck: cards::Deck,
    secrets: Secrets,
    /// Por onde o painel pede ligações aos serviços de outro computador.
    doors: Doors,
    /// Servidor que diz a cada nó como a internet o vê; vazio = desligado.
    stun: Arc<Mutex<String>>,
    host: Arc<Host>,
    /// Gestos dos outros para este computador.
    acts: UnboundedSender<Act>,
    /// Que sessão do sistema deve estar aberta: `Some(com ecrã)`.
    wanted: watch::Sender<Option<bool>>,
    /// Quando esteve cá pela última vez alguém que o pode usar.
    guest_at: Option<Instant>,
    pilot: Pilot,
    room: Room,
    /// Uma captura e uma codificação para todos os que veem o mesmo.
    casts: Arc<Casts>,
    viewer: Viewer,
    devices: Vec<Device>,
    watching_adb: bool,
    /// Monitor extra pedido antes de o acordo chegar na configuração.
    pending_monitor: Option<String>,
    size: (u32, u32),
    /// Monitores deste computador e a célula que cada um tem na grelha.
    monitors: Vec<Monitor>,
    cells: Cells,
    /// Monitores daqui a mostrar o ecrã de um nó: nome do monitor → nó (`hub/screens/project.rs`).
    projected: BTreeMap<String, String>,
    /// O sistema já deixa que controlem este computador.
    ready: bool,
    bluetooth: String,
    sound: sound::Sound,
    /// O vigia da área de transferência daqui.
    copies: crate::clipboard::watch::Watcher,
    shared: clipboard::Shared,
    restore: restore::Memory,
    session: session::Sessions,
    problems: Problems,
    told: Status,
    told_at: Instant,
    /// A janela solta: a daqui que um nó mostra, e os visores que outros pedem.
    window_share: appwindow::State,
    blocked: blocked::Blocked,
    uac: uac::Uac,
    /// O arrasto de ficheiros a atravessar, de cá para lá e de lá para cá.
    carry: edgedrop::Carry,
}

/// Por onde se mexe neste computador.
struct System {
    host: Arc<Host>,
    acts: UnboundedSender<Act>,
    grab: UnboundedSender<Grab>,
    wanted: watch::Sender<Option<bool>>,
    shared: watch::Sender<Watching>,
}

#[derive(Default)]
struct Problems {
    capture: String,
    host: String,
    network: String,
}

impl Hub {
    /// Aplica a lista de acordos válidos; o que saiu dela acaba já.
    pub fn configure(&mut self, mut config: Config) {
        let shut = self.gate_config(&mut config);
        self.name = config.name;
        self.cells = config.screens;
        self.sound.choose(config.sound);
        *self.stun.lock().unwrap() = config.stun;
        self.room.max = config.max_guests;
        let kept = |id: &str, key: &str| config.nodes.iter().any(|node| node.id == id && node.key == key);
        let gone: Vec<String> = self.peers.iter().filter(|(id, peer)| !kept(id, &peer.node.key)).map(|(id, _)| id.clone()).collect();
        for id in gone {
            eprintln!("a configuração retirou um nó ou mudou-lhe a chave");
            self.unproject_lost(&id);
            self.lose(&id);
            uac::scope::forget_scope(&self.dir, &id);
            self.peers.remove(&id);
        }
        self.uac_agreements(config.listed, &config.nodes);
        self.trust(&config.nodes, &config.tunnels);
        self.deck.keep(&mut config.tunnels, &self.events);
        self.keep_lanes(config.tunnels);
        let (mut to_show, mut to_project, mut to_quiet) = (vec![], vec![], vec![]);
        let mut to_pin: Vec<(String, String)> = vec![];
        let (mut to_move, mut to_unseat, mut to_restore, mut to_debug) = (vec![], vec![], vec![], vec![]);
        for node in config.nodes {
            // Sessão de ecrã externo acabada no painel: o monitor não volta.
            if self.peers.get(&node.id).is_some_and(|peer| peer.node.shows_mine() && !node.shows_mine()) {
                self.restore.note(&node.id, |open| open.monitor = false);
            }
            match self.peers.get_mut(&node.id) {
                Some(peer) => {
                    to_unseat.push((node.id.clone(), peer.node.lost_cells(&node)));
                    if node.restore_approved > peer.node.restore_approved {
                        to_restore.push(node.id.clone());
                    }
                    if node.view > peer.node.view {
                        to_show.push(node.id.clone());
                    }
                    if node.project > peer.node.project {
                        to_project.push(node.id.clone());
                    }
                    if node.screen_project > peer.node.screen_project {
                        to_pin.push((node.id.clone(), node.screen_project_monitor.clone()));
                    }
                    if peer.node.drives_me() && !node.drives_me() {
                        to_quiet.push(node.id.clone());
                    }
                    if screens::moved(&peer.node, &node) {
                        to_move.push(node.id.clone());
                    }
                    if debug::fresh(&peer.node, &node) {
                        to_debug.push(node.id.clone());
                    }
                    // Desligado, nada fica à espera.
                    peer.awaiting_pin &= node.restore;
                    peer.update(node);
                }
                None => {
                    if let Some(peer) = Peer::new(node, &self.dir, &self.events) {
                        self.peers.insert(peer.node.id.clone(), peer);
                    }
                }
            }
        }
        self.shut(&shut);
        self.end_views();
        to_debug.iter().for_each(|id| self.ask_debug(id));
        for id in to_quiet {
            self.let_go(&id);
        }
        for (id, lost) in to_unseat {
            self.unseat(&id, lost);
        }
        self.yield_to_control();
        self.keep_monitors();
        for id in to_show {
            self.show(&id);
        }
        for id in to_project {
            self.offer_monitor(&id);
        }
        for (id, monitor) in to_pin {
            if monitor.is_empty() {
                self.unproject_node(&id);
            } else {
                self.project_monitor(&id, &monitor);
            }
        }
        if let Some(node) = self.pending_monitor.take() {
            self.offer_monitor(&node);
        }
        for id in to_restore {
            self.restore_approved(&id);
        }
        let phones = self.peers.values().any(|peer| peer.node.mobile && (peer.node.is_mine_to_control() || peer.node.shows_mine()));
        if !self.watching_adb && (phones || self.serves_phones()) {
            self.watching_adb = true;
            tokio::spawn(adb::watch(events::forward(&self.events, Event::Devices)));
        }
        for id in to_move {
            self.move_monitor(&id);
        }
        self.lay_out(true);
        self.arrange();
    }

    /// Depois de qualquer mudança em nós ou canais.
    fn arrange(&mut self) {
        self.attach_phones();
        self.greet();
        self.place_sound();
        self.wish_host();
        self.tell_room();
        // Uma pergunta do sistema de cada vez: a de captar espera pela de ser controlado.
        let asking = self.wanted.borrow().is_some() && !self.ready && self.problems.host.is_empty();
        self.pilot.arrange(&mut self.peers, !asking);
        self.check_window();
        self.peers.values().for_each(Peer::tell_window);
        self.tell(false);
    }

    pub fn tick(&mut self) {
        self.tend();
        self.session_tick();
        self.beat();
        self.announce_update();
        self.note_stuck();
        self.exit_tick();
        self.tell_unseen();
        self.keep_walls();
        self.watch_copies();
        self.carry_tick();
        self.uac_enrol_tick();
        self.uac_retire_tick();
        self.check_window();
        self.greet();
        self.wish_host();
        self.pilot.suspend(self.peers.values().any(Peer::is_steering_me));
        self.room.moved = true;
        self.settle_room();
        self.tell_room();
        self.peers.values_mut().for_each(Peer::tell_path);
        self.tell(false);
    }
}
