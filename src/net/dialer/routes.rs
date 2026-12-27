//! Os caminhos até um nó: por que placa se sai e para que endereço.
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::Result;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::{TcpSocket, TcpStream};
use tokio::time::timeout;

use super::super::listener::tune;
use super::super::{PORT, interfaces};

const PATIENCE: Duration = Duration::from_secs(3);

/// Placa por onde sair e o endereço dela.
pub type Through = Option<(String, IpAddr)>;

pub fn routes(hosts: &[String]) -> Vec<(SocketAddr, Through)> {
    let mut found = vec![];
    for ip in hosts.iter().filter_map(|host| host.parse::<IpAddr>().ok()).filter(|ip| !interfaces::is_own(ip)) {
        let near = interfaces::towards(&ip);
        if near.is_empty() && !matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local()) {
            found.push((SocketAddr::new(ip, PORT), None));
        }
        for interface in near {
            let mut address = SocketAddr::new(ip, PORT);
            if let SocketAddr::V6(v6) = &mut address {
                v6.set_scope_id(interface.index.unwrap_or(0));
            }
            found.push((address, Some((interface.name.clone(), interface.ip()))));
        }
    }
    found
}

pub async fn open(address: SocketAddr, through: &Through) -> Result<TcpStream> {
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, Some(Protocol::TCP))?;
    if let Some((_name, local)) = through {
        // Duas placas na mesma rede: sem isto o sistema usava sempre a mesma.
        #[cfg(target_os = "linux")]
        let _ = socket.bind_device(Some(_name.as_bytes()));
        #[cfg(target_os = "macos")]
        interfaces::use_only(&socket, _name, local.is_ipv4());
        if local.is_ipv4() {
            socket.bind(&SocketAddr::new(*local, 0).into())?;
        }
    }
    socket.set_nonblocking(true)?;
    let stream = timeout(PATIENCE, TcpSocket::from_std_stream(socket.into()).connect(address)).await??;
    tune(&stream);
    Ok(stream)
}
