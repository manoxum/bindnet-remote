//! Os serviços levados pelos canais do agente: os deste computador, usados por um celular, e os que
//! dois computadores trocam pela internet direta.
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use bindnet_p2p::home;

use super::Hub;
use super::peer::Task;
use super::status::describe;
use super::usage::steady;
use crate::direct::{Guard, MEDIUM};
use crate::ipc::{LinkStatus, TunnelNode};
use crate::link::{Link, Media, Rules};
use crate::net::{Connected, interfaces};
use crate::phone::{Device, adb};
use crate::tunnel::entrance::Door;
use crate::tunnel::{Target, Tunnel};
use crate::wire::frames::{HELLO, ROUTES};
use crate::wire::messages::{Abilities, Greeting, encode};
use crate::wire::pacts::Pact;

/// O nginx do Bindnet, que confere o token de cada pedido como em qualquer rede. Só se lá
/// chega com o nome do canal dos emparelhados (o DirectDomain do backend): com outro nome,
/// o pedido passaria por ser deste computador.
const SERVICES: Target = Target { address: SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 443), tls_name: Some("mesh-direct.bindnet.internal") };

pub struct Lane {
    node: TunnelNode,
    tunnel: Arc<Tunnel>,
    _pump: Task,
}

impl Lane {
    /// O nó e os canais que tem abertos.
    pub(super) fn describe(&self) -> (String, Vec<LinkStatus>) {
        let busy = |link: &Link| if (link.rate().sent, link.rate().received) == (0, 0) { "idle" } else { "services" };
        (self.node.node.clone(), steady(self.tunnel.links.links()).iter().map(|link| describe(link, busy(link))).collect())
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.tunnel.links.close();
    }
}

impl Hub {
    /// Um emparelhamento que acabou fecha logo o que tinha aberto.
    pub(super) fn keep_lanes(&mut self, nodes: Vec<TunnelNode>) {
        self.lanes.retain(|_, lane| nodes.contains(&lane.node));
        for node in nodes.into_iter().filter(|node| node.secret().is_some()) {
            self.lanes.entry(node.id.clone()).or_insert_with(|| {
                let tunnel = if node.entrance().is_some() { Tunnel::between_computers(node.issuer, SERVICES) } else { Tunnel::new(node.issuer, SERVICES) };
                // O painel já só diz os meios que os dois aceitam. O gateway apenas apresenta.
                let rules = Rules::only(Media::theirs(&node.media).without("gateway"));
                tunnel.links.accept(rules);
                tunnel.links.respect(rules);
                Lane { _pump: Task::spawn(tunnel.clone().pump()), tunnel, node }
            });
        }
        let door = |lane: &Lane| {
            let (opens, asks) = (lane.node.entrance(), lane.node.asks());
            Some((lane.node.secret()?.id, Door { opens: opens.is_some(), key: opens.or(asks)?, tunnel: lane.tunnel.clone() }))
        };
        *self.doors.lock().unwrap() = self.lanes.values().filter_map(door).collect();
    }

    /// Algum celular usa os serviços daqui: pode chegar também por cabo.
    pub(super) fn serves_phones(&self) -> bool {
        self.lanes.values().any(|lane| lane.node.entrance().is_none())
    }

    /// Fica com o canal se for de serviços; senão devolve-o.
    pub(super) fn join_lane(&mut self, new: Connected) -> Option<Connected> {
        let Some(lane) = self.lanes.values().find(|lane| lane.node.secret().is_some_and(|secret| secret.id == new.node)) else { return Some(new) };
        let open = if lane.node.entrance().is_some() { Link::for_computers } else { Link::for_services };
        let link = open(new.medium, new.path, new.remote, new.dialed);
        link.spoke_old(!new.reader.renews());
        if !lane.tunnel.links.add(link.clone()) {
            return None;
        }
        eprintln!("serviços: {} ligou-se por {}", lane.node.name, link.medium.name);
        link.send(HELLO, encode(&self.introduction()));
        let tunnel = lane.tunnel.clone();
        link.through_hotspot(link.medium.kind == "network" && interfaces::hotspot(&link.path, &link.remote));
        let pact = lane.node.secret().as_ref().map(Pact::of);
        let meeting = lane.node.secret().and_then(|secret| self.introduce(&link, &tunnel.links, secret));
        let direct = link.medium.kind == MEDIUM;
        let guard = Guard::new(link.clone(), || {});
        let work = async move {
            let _guard = guard;
            let receive = |kind, data: Vec<u8>| match (kind, &meeting) {
                _ if !tunnel.links.admits(kind, &data, link.medium.kind) => {}
                (ROUTES, Some(meeting)) => meeting.receive(&data),
                (HELLO, _) => {
                    if let Some(pact) = &pact {
                        link.introduced(&data, pact);
                    }
                    tunnel.receive(&link, kind, data);
                }
                _ => tunnel.receive(&link, kind, data),
            };
            link.run(new.reader, new.writer, receive).await;
        };
        // O que toca na rede direta fica no fio dela.
        if direct {
            drop(home::spawn(work))
        } else {
            drop(tokio::spawn(work))
        }
        None
    }

    /// Uma vez por segundo: o Bluetooth de quem já tem outro meio fica de reserva.
    pub(super) fn tend(&self) {
        self.peers.values().for_each(|peer| peer.links.tend());
        self.lanes.values().for_each(|lane| lane.tunnel.links.tend());
    }

    /// O controle do mesmo nó tem prioridade sobre os serviços.
    pub(super) fn yield_to_control(&self) {
        for lane in self.lanes.values() {
            *lane.tunnel.control.lock().unwrap() = self.peers.get(&lane.node.node).map(|peer| peer.links.clone());
        }
    }

    /// Para quem só usa os serviços ou empresta a câmara: nada diz do controle nem do ecrã.
    pub(super) fn introduction(&self) -> Greeting {
        Greeting {
            name: self.name.clone(),
            os: std::env::consts::OS.into(),
            addresses: interfaces::addresses(),
            bluetooth: self.bluetooth.clone(),
            can: Abilities::MINE,
            ..Greeting::default()
        }
    }

    /// Cada celular por cabo passa a chegar aqui, mesmo sem acordo de controle.
    pub(super) fn open_cables(&self, devices: &[Device]) {
        if !self.serves_phones() {
            return;
        }
        for device in devices.iter().filter(|device| !self.devices.contains(device)) {
            let serial = device.serial.clone();
            tokio::spawn(async move { adb::open_way_back(&serial).await });
        }
    }
}
