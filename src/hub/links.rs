use super::clipboard::agreed;
use std::sync::Arc;

use bindnet_p2p::home;

mod arrivals;
mod meeting;

use arrivals::Arrivals;

use super::screens::fence::open_size;
use super::{Hub, Peer};
use crate::direct::{Guard, MEDIUM};
use crate::link::{Link, Media, Rules};
use crate::net::{Connected, interfaces};
use crate::udp::{self, Inbox, Upgrade};
use crate::wire::frames::{HELLO, ROUTES, SHOW_MONITOR, UDP_ANSWER, UDP_OFFER};
use crate::wire::messages::{Abilities, Greeting, Monitor, encode};
use crate::wire::pacts::Pact;

impl Hub {
    /// Um canal novo, já autenticado.
    pub fn connect(&mut self, new: Connected) {
        let Some(new) = self.join_lane(new).and_then(|new| self.deck.join(new, &self.introduction())) else { return };
        let size = open_size(self.size, &self.monitors, &self.projected);
        let Some(peer) = self.peers.values_mut().find(|peer| peer.node.secret().is_some_and(|secret| secret.id == new.node)) else { return };
        let link = Link::new(new.medium, new.path, new.remote, new.dialed);
        link.spoke_old(!new.reader.renews());
        let true = peer.links.add(link.clone()) else { return };
        // Voltou: o aviso de atualização já não explica nada.
        peer.away = None;
        link.through_hotspot(link.medium.kind == "network" && interfaces::hotspot(&link.path, &link.remote));
        let greeting = greeting(&self.name, size, &self.monitors, &self.bluetooth, peer, self.ready, self.session.locks.code(&peer.node.id));
        link.send(HELLO, encode(&greeting));
        let inbox = Arc::new(Arrivals {
            node: peer.node.id.clone(),
            events: self.events.clone(),
            sender: peer.sender.clone(),
            receiver: peer.receiver.clone(),
            links: peer.links.clone(),
        });
        let upgrade = new.ends.map(|ends| Upgrade::start(link.clone(), ends, peer.links.clone(), inbox.clone()));
        let (links, secret) = (peer.links.clone(), peer.node.secret());
        let pact = secret.as_ref().map(Pact::of);
        let meeting = secret.and_then(|secret| self.introduce(&link, &links, secret));
        if let Some(session) = new.flows {
            let (link, inbox) = (link.clone(), inbox.clone());
            home::spawn(async move { udp::serve(&link, session, &links, &inbox).await });
        }
        let told = inbox.clone();
        let guard = Guard::new(link.clone(), move || told.closed());
        let direct = link.medium.kind == MEDIUM;
        let work = async move {
            let guard = guard;
            let receive = |kind, data: Vec<u8>| {
                if let (HELLO, Some(pact)) = (kind, &pact) {
                    link.introduced(&data, pact);
                }
                if let (HELLO | UDP_OFFER | UDP_ANSWER, Some(upgrade)) = (kind, &upgrade) {
                    upgrade.receive(kind, &data);
                }
                match &meeting {
                    Some(meeting) if kind == ROUTES => meeting.receive(&data),
                    _ => inbox.receive(&link, kind, data),
                }
            };
            link.run(new.reader, new.writer, receive).await;
            drop(guard);
            inbox.closed();
        };
        // O que toca na rede direta fica no fio dela.
        if direct { drop(home::spawn(work)) } else { drop(tokio::spawn(work)) }
    }

    pub fn closed(&mut self, node: &str) {
        if let Some(peer) = self.peers.get(node) {
            eprintln!("canal com {} fechou; restam {}", peer.node.name, peer.links.links().len());
        }
        if self.peers.get(node).is_some_and(|peer| peer.links.links().is_empty()) {
            self.drop_out(node);
        }
        self.arrange();
    }

    /// Ficou sem ligação ou sem acordo: nada pode ficar premido nem à vista.
    pub fn lose(&mut self, node: &str) {
        self.session.locks.lost(node);
        self.drop_carry_of(node);
        self.cancel_landing(node, true);
        self.forget_relay(node);
        self.uac_enrol_lost(node);
        let Some(peer) = self.peers.get_mut(node) else { return };
        if peer.by_adb().is_none() {
            self.pilot.forget(node);
        }
        // Quem tinha um pedido à vista fica a saber que acabou, ou que não se sabe como.
        peer.view_gone(false);
        peer.bolt_gone();
        (peer.uac, peer.walled) = (None, None);
        (peer.entered, peer.last_gesture, peer.showing, peer.sent_home) = (false, None, None, None);
        (peer.entered_by, peer.frameless, peer.windowed, peer.borrowed) = (None, false, false, false);
        (peer.offered, peer.lost, peer.awaiting_pin, peer.blocked) = (false, true, false, false);
        // Um monitor pedido com o outro fora de vista nao segue depois da queda sem o PIN.
        peer.unsent = false;
        peer.links.watch(false);
        // O gateway que os apresenta pode continuar: ele não se volta a apresentar por ali.
        if peer.links.forget() {
            peer.greeting = None;
            peer.greeted.clear();
        }
        if peer.by_adb().is_none() {
            peer.window = None;
        }
        self.uac_left(node);
        self.uac_view_left(node);
        self.unlock_left(node);
        self.leave_room(node);
        self.end_window(node);
    }

    /// Conta aos outros o que mudou neste computador.
    pub fn greet(&mut self) {
        let size = open_size(self.size, &self.monitors, &self.projected);
        for peer in self.peers.values_mut().filter(|peer| peer.greeting.is_some()) {
            let hello = encode(&greeting(&self.name, size, &self.monitors, &self.bluetooth, peer, self.ready, self.session.locks.code(&peer.node.id)));
            if hello != peer.greeted {
                peer.links.introduce(&hello);
                peer.greeted = hello;
            }
        }
    }

    pub fn greeted(&mut self, node: &str, data: &[u8]) {
        let seats = self.pilot.seats(&self.peers);
        let Some(peer) = self.peers.get_mut(node) else {
            eprintln!("apresentação de {node} perdida: nó desconhecido");
            return;
        };
        let Ok(greeting) = serde_json::from_slice::<Greeting>(data) else {
            eprintln!("apresentação de {node} perdida: não leu");
            return;
        };
        peer.links.respect(Rules { control: Media::theirs(&greeting.control_media), display: Media::theirs(&greeting.display_media) });
        super::uac::met(&self.dir, peer, &greeting);
        let before = peer.meet(greeting);
        peer.find();
        if peer.unsent && peer.connected() && !peer.out_of_sight() {
            peer.unsent = false;
            peer.links.send(SHOW_MONITOR, vec![]);
        }
        // Só agora se sabe que monitores tem: cada um pode ter a sua célula entre dois daqui.
        self.bar_changed(node, before);
        if self.pilot.seats(&self.peers) != seats {
            self.lay_out(false);
        }
        self.session_present(node);
        self.resume(node);
        self.arrange();
        self.reopen(node);
    }

    /// Larga o que o nó tem premido aqui.
    pub fn let_go(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node) {
            peer.entered = false;
            peer.last_gesture = None;
            peer.entered_by = None;
        }
        crate::input::edge::fence::lost();
        self.uac_left(node);
        self.release_window(node);
        self.leave_room(node);
        self.pilot.suspend(self.peers.values().any(Peer::is_steering_me));
    }
}

fn greeting(name: &str, size: (u32, u32), monitors: &[Monitor], bluetooth: &str, peer: &Peer, ready: bool, gate: &str) -> Greeting {
    Greeting {
        name: name.into(),
        os: std::env::consts::OS.into(),
        width: size.0,
        height: size.1,
        accepts: peer.node.controls_me() && ready,
        gate: gate.into(),
        takes_files: Some(peer.node.clipboard_files),
        boot: super::session::BOOT.clone(),
        addresses: interfaces::addresses(),
        bluetooth: bluetooth.into(),
        screens: if monitors.len() > 1 { monitors.to_vec() } else { vec![] },
        control_media: peer.node.rules().control.names(),
        display_media: peer.node.rules().display.names(),
        speaker: peer.node.uses_mine(),
        udp: true,
        // Só se pede cada cópia a quem o acordo a deixa pôr aqui: o outro nem a envia.
        can: Abilities { shares_copies: Abilities::MINE.shares_copies && agreed(&peer.node), ..Abilities::MINE },
        cursors: true,
        yields: true,
        uac_key: if peer.node.is_mine_to_control() { peer.trust.offered() } else { String::new() },
        ..Greeting::default()
    }
}
