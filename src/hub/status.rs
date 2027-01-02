use std::{collections::BTreeMap, sync::Arc, time::Duration};

use tokio::time::Instant;

use super::crowd::Room;
use super::lanes::Lane;
use super::{Hub, Peer, usage};
use crate::ipc::{LinkStatus, NodeStatus, Status, Tell, tell};
use crate::link::{Link, Session};
use crate::net::interfaces;

/// O painel dá o agente por fechado sem notícias em 30 s.
const AT_LEAST: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq)]
pub(super) struct InUse {
    peers: u64,
    driving: bool,
}

impl Hub {
    /// O que está em uso agora, resumido: quem controla, vê ou ouve quem.
    pub(super) fn in_use(&self) -> InUse {
        let bits = |peer: &Peer| [peer.is_controlling_me(), peer.showing.is_some(), peer.window.is_some(), peer.usage.hearing()].map(u64::from);
        let peers = self.peers.values().fold(1, |all: u64, peer| bits(peer).into_iter().fold(all, |all, bit| all.rotate_left(1) ^ bit));
        InUse { peers, driving: self.pilot.driving() }
    }

    /// Conta logo que uma sessão começa ou acaba: as pastas partilhadas afastam-se do controle com isto.
    pub(super) fn tell_changes(&mut self, before: InUse) {
        if self.in_use() != before {
            self.tell(false);
        }
    }

    /// Conta o estado ao painel se mudou, ou de vez em quando.
    pub fn tell(&mut self, always: bool) {
        let target = self.pilot.target();
        let problems = [self.problems.network.clone(), self.problems.of_system()];
        let services: BTreeMap<_, _> = self.lanes.values().map(Lane::describe).collect();
        let node = |(id, peer): (&String, &Peer)| {
            let served = services.get(id).is_some_and(|links| !links.is_empty());
            let status = status_of(peer, &self.room, target.as_ref() == Some(id), self.speaks_to(id), served, self.session.locks.locked(id));
            (id.clone(), NodeStatus { uac_watches: self.uac_watches(id, peer), uac_admits: self.uac_admits(id, peer), ..status })
        };
        let status = Status {
            host: self.name.clone(),
            os: std::env::consts::OS,
            width: self.size.0,
            height: self.size.1,
            problem: problems
                .iter()
                .map(String::as_str)
                .chain([crate::input::layout_notice(), self.blocked_notice(), self.window_notice(), self.deaf_notice()])
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            stopped: self.problems.stopped(),
            adb_devices: self.devices.clone(),
            screens: self.monitors.clone(),
            projected: self.projected.clone(),
            nodes: self.peers.iter().map(node).collect(),
            services,
            cables: interfaces::cables(),
            bridges: interfaces::bridges(),
            outputs: self.sound.outputs().to_vec(),
            sound_on: self.sound.on(),
            cards: self.deck.describe(),
            card_support: self.deck.support.clone(),
        };
        if always || status != self.told || self.told_at.elapsed() > AT_LEAST {
            tell(&Tell::Status(&status));
            (self.told, self.told_at) = (status, Instant::now());
        }
    }
}

pub(super) fn describe(link: &Link, usage: &'static str) -> LinkStatus {
    let rate = link.rate();
    // Décimas chegam: evita um aviso por cada microssegundo.
    let latency_ms = link.measured().map(|rtt| (rtt.as_secs_f64() * 10000.0).round() / 10.0);
    // Centésimas: por cabo, um milissegundo já é o dobro do que se quer.
    let hundredths = |time: Duration| (time.as_secs_f64() * 100_000.0).round() / 100.0;
    let spread = link.spread();
    let name = if link.udp { format!("{} por UDP", link.medium.name) } else { link.medium.name.clone() };
    LinkStatus {
        name,
        kind: link.medium.kind,
        latency_ms,
        latency_p50_ms: spread.map(|spread| hundredths(spread.p50)),
        latency_p95_ms: spread.map(|spread| hundredths(spread.p95)),
        latency_samples: spread.map(|spread| spread.samples),
        hotspot: link.is_hotspot(),
        usage,
        sent_kbps: rate.sent,
        received_kbps: rate.received,
        best_kbps: rate.best,
        carries: Some(link.carries()),
    }
}

fn status_of(peer: &Peer, room: &Room, driving: bool, speaking: bool, served: bool, gated: bool) -> NodeStatus {
    let (control, bulk) = (peer.links.of(Session::Control), peer.links.bulk());
    let display = peer.links.of(Session::Display).filter(|_| peer.is_projecting());
    let mut links: Vec<LinkStatus> = usage::steady(peer.links.links())
        .iter()
        .map(|link| {
            let used_by = |other: &Arc<Link>| Arc::ptr_eq(link, other);
            let usage = if control.as_ref().is_some_and(used_by) || display.as_ref().is_some_and(used_by) {
                "control"
            } else if !peer.sending.is_empty() && bulk.iter().any(|route| used_by(&route.link)) {
                "files"
            } else {
                "idle"
            };
            describe(link, usage)
        })
        .collect();
    let direct = usage::direct_of(peer);
    let size = peer.reachable();
    if peer.by_adb().is_some() && size.is_some() {
        links.push(LinkStatus { name: "USB (adb)".into(), kind: "usb", usage: "control", carries: Some(peer.usage.cable.recent()), ..LinkStatus::default() });
    }
    let (width, height) = size.unwrap_or_default();
    let [uac_key, uac_print, uac_own_print] = peer.trust.told();
    let refused = peer.connected() && !peer.node.mobile && peer.node.is_mine_to_control() && peer.greeting.as_ref().is_some_and(|greeting| !greeting.accepts);
    let problem = if peer.blocked {
        super::blocked::THERE
    } else if let Some(text) = super::phones::lacks_of(peer, served) {
        text
    } else if peer.expecting && peer.offered {
        "À espera do telefone: abra nele o Bindnet e o ecrã do monitor extra."
    } else if refused {
        "O outro computador ainda não deu a permissão do sistema para ser controlado."
    } else if !peer.connected() && peer.is_back_to_old() {
        "O outro nó voltou a uma versão antiga do Bindnet, que já não se aceita neste emparelhamento. Atualize-o, ou emparelhe de novo."
    } else if peer.greeting.is_some() && peer.links.links().is_empty() && direct.is_some_and(|direct| direct.state == "connecting") {
        "A abrir a internet direta entre os dois nós."
    } else if peer.greeting.is_some() && peer.links.links().is_empty() {
        "Ligados, mas sem um meio de ligação que os dois aceitem para estas sessões."
    } else {
        ""
    };
    NodeStatus {
        connected: peer.connected() || size.is_some(),
        awaiting_pin: peer.awaiting_pin,
        gated,
        controlling: driving || peer.window.is_some(),
        controlled: peer.is_controlling_me(),
        projecting: peer.is_projecting(),
        projected_there: peer.showing.is_some() && peer.usage.shown_projected,
        extended: peer.monitor,
        window_state: peer.takes_window_state(),
        width: width as u32,
        height: height as u32,
        problem: problem.into(),
        links,
        sessions: usage::sessions(peer, driving),
        screens: peer.greeting.as_ref().map(|greeting| greeting.screens.clone()).unwrap_or_default(),
        uac_key,
        uac_print,
        uac_own_print,
        uac_watches: None,
        uac_admits: None,
        speaker: peer.can_speak(),
        speaking,
        hearing: peer.usage.hearing(),
        p2p: direct,
        debug: super::debug::status(peer),
        viewing: peer.is_watching_me(),
        acting: room.acting(&peer.node.id),
        color: room.color(&peer.node.id),
    }
}
