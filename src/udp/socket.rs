use std::io::Result;
use std::net::{IpAddr, SocketAddr};

use bindnet_p2p::path::socket::mark;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;

/// Uma porta escolhida pelo sistema, na placa por onde já passa o canal TCP até `remote`.
pub fn open(local: IpAddr, remote: &IpAddr, scope: u32) -> Result<UdpSocket> {
    let mut address = SocketAddr::new(local, 0);
    if let SocketAddr::V6(v6) = &mut address {
        v6.set_scope_id(scope);
    }
    let socket = Socket::new(Domain::for_address(address), Type::DGRAM, Some(Protocol::UDP))?;
    // Duas placas na mesma rede: sem isto o sistema usava sempre a mesma.
    #[cfg(target_os = "linux")]
    if let Some(name) = crate::net::interfaces::name_between(&local, remote) {
        let _ = socket.bind_device(Some(name.as_bytes()));
    }
    mark(&socket, local.is_ipv4());
    socket.bind(&address.into())?;
    socket.set_nonblocking(true)?;
    UdpSocket::from_std(socket.into())
}
