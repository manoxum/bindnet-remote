//! Os celulares que usam os serviços deste computador pelos canais do agente.
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use bindnet_p2p::home;

use super::Hub;
use super::peer::Task;
use super::status::{describe, steady};
use crate::direct::{Guard, MEDIUM};
use crate::ipc::{LinkStatus, TunnelNode};
use crate::link::{Link, Media, Rules};
use crate::net::{Connected, interfaces};
use crate::phone::{Device, adb};
use crate::tunnel::{Target, Tunnel};
use crate::wire::frames::{HELLO, ROUTES};
use crate::wire::messages::{Greeting, encode};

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
                let tunnel = Tunnel::new(node.issuer, SERVICES);
                // O painel já só diz os meios que os dois aceitam. O gateway apenas apresenta.
                let rules = Rules::only(Media::theirs(&node.media).without("gateway"));
                tunnel.links.accept(rules);
                tunnel.links.respect(rules);
                Lane { _pump: Task::spawn(tunnel.clone().pump()), tunnel, node }
            });
        }
    }

    /// Fica com o canal se for de serviços; senão devolve-o.
    pub(super) fn join_lane(&mut self, new: Connected) -> Option<Connected> {
        let Some(lane) = self.lanes.values().find(|lane| lane.node.secret().is_some_and(|secret| secret.id == new.node)) else { return Some(new) };
        let link = Link::for_services(new.medium, new.path, new.remote, new.dialed);
        if !lane.tunnel.links.add(link.clone()) {
            return None;
        }
        eprintln!("serviços: {} ligou-se por {}", lane.node.name, link.medium.name);
        link.send(HELLO, encode(&self.introduction()));
        let tunnel = lane.tunnel.clone();
        let meeting = lane.node.secret().and_then(|secret| self.introduce(&link, &tunnel.links, secret));
        let direct = link.medium.kind == MEDIUM;
        let guard = Guard::new(link.clone(), || {});
        let work = async move {
            let _guard = guard;
            let receive = |kind, data: Vec<u8>| match (kind, &meeting) {
                _ if !tunnel.links.admits(kind, &data, link.medium.kind) => {}
                (ROUTES, Some(meeting)) => meeting.receive(&data),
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

    /// O controle do mesmo celular tem prioridade sobre os serviços.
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
            ..Greeting::default()
        }
    }

    /// Cada celular por cabo passa a chegar aqui, mesmo sem acordo de controle.
    pub(super) fn open_cables(&self, devices: &[Device]) {
        if self.lanes.is_empty() {
            return;
        }
        for device in devices.iter().filter(|device| !self.devices.contains(device)) {
            let serial = device.serial.clone();
            tokio::spawn(async move { adb::open_way_back(&serial).await });
        }
    }
}
