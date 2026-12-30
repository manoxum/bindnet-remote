//! O que conta como um canal de perto. Na dúvida, não.
use std::net::{IpAddr, SocketAddr, UdpSocket};

use crate::hub::session::local;
use crate::link::Link;

/// O cabo, ou a rede local sem passar por um túnel; o Bluetooth, a internet e o gateway não.
pub fn near(link: &Link) -> bool {
    match link.medium.kind {
        "usb" => true,
        "network" => local(&link.remote) && !tunnelled(&link.remote),
        _ => false,
    }
}

/// A placa por onde se sai para lá denuncia uma VPN, que também usa endereços de casa.
fn tunnelled(remote: &str) -> bool {
    let address = remote.parse::<SocketAddr>().map(|socket| socket.ip()).or_else(|_| remote.parse::<IpAddr>());
    let Ok(to) = address.map(|ip| ip.to_canonical()) else { return true };
    let any = if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    // Ligar um socket UDP não envia nada: só pergunta ao sistema por onde sairia.
    let from = UdpSocket::bind(any).and_then(|socket| socket.connect((to, 9)).and_then(|()| socket.local_addr()));
    let Ok(from) = from else { return true };
    let cards = if_addrs::get_if_addrs().unwrap_or_default();
    cards.iter().find(|card| card.ip() == from.ip()).is_none_or(|card| tunnel(&card.name))
}

pub fn tunnel(name: &str) -> bool {
    let name = name.to_lowercase();
    ["tun", "tap", "ppp", "wg", "ipsec", "utun", "clat", "zt"].iter().any(|start| name.starts_with(start))
        || ["vpn", "wintun", "wireguard", "tailscale", "zerotier"].iter().any(|word| name.contains(word))
}
