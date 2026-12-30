//! Os endereços por onde este lado pode ser alcançado: os das placas e o que se vê de fora.
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use tokio::time::{Instant, timeout_at};

use crate::path::routes::{MAX_ADDRESSES, usable};
use crate::path::socket::Sockets;
use crate::path::stun::Query;

/// Tudo isto, com a procura do nome do servidor.
const PATIENCE: Duration = Duration::from_millis(2500);
/// Já com uma resposta, quanto se espera pela da outra família.
const OTHER: Duration = Duration::from_millis(150);
/// Um pedido perdido repete-se, cada vez mais devagar.
const AGAIN: Duration = Duration::from_millis(250);

pub struct Candidates {
    pub addresses: Vec<SocketAddr>,
    /// O servidor respondeu: há UDP para a internet.
    pub seen: bool,
}

pub async fn gather(sockets: &Sockets, stun: &str, local: &[IpAddr]) -> Candidates {
    let seen = if stun.is_empty() { vec![] } else { outside(sockets, stun).await };
    let near = local.iter().filter_map(|ip| Some(SocketAddr::new(*ip, sockets.port(ip)?)));
    let mut addresses: Vec<SocketAddr> = vec![];
    for address in seen.iter().copied().chain(near).filter(usable) {
        if !addresses.contains(&address) && addresses.len() < MAX_ADDRESSES {
            addresses.push(address);
        }
    }
    Candidates { addresses, seen: !seen.is_empty() }
}

/// O endereço IPv4 com que o servidor vê este socket, que é só de quem chama.
pub async fn seen_by(socket: &tokio::net::UdpSocket, stun: &str, patience: Duration) -> Option<SocketAddr> {
    let end = Instant::now() + patience;
    let server = timeout_at(end, tokio::net::lookup_host(stun)).await.ok()?.ok()?.find(SocketAddr::is_ipv4)?;
    let (query, mut buffer, mut pause) = (Query::new().ok()?, [0; 1500], AGAIN);
    while Instant::now() < end {
        socket.send_to(&query.packet(), server).await.ok()?;
        let again = (Instant::now() + pause).min(end);
        pause *= 2;
        while let Ok(Ok((size, from))) = timeout_at(again, socket.recv_from(&mut buffer)).await {
            if from == server
                && let Some(address) = query.read(&buffer[..size])
            {
                return Some(address);
            }
        }
    }
    None
}

/// O que o servidor vê, em cada família de endereços em que ele responda.
async fn outside(sockets: &Sockets, stun: &str) -> Vec<SocketAddr> {
    let mut end = Instant::now() + PATIENCE;
    let (Ok(Ok(found)), Ok(query)) = (timeout_at(end, tokio::net::lookup_host(stun)).await, Query::new()) else { return vec![] };
    let mut servers: Vec<SocketAddr> = vec![];
    for server in found {
        if sockets.towards(&server).is_some() && !servers.iter().any(|other| other.is_ipv4() == server.is_ipv4()) {
            servers.push(server);
        }
    }
    let (mut seen, mut pause, mut buffer) = (vec![], AGAIN, [0; 1500]);
    while !servers.is_empty() && Instant::now() < end {
        // Sem caminho para uma das famílias, não se fica à espera dela.
        servers.retain(|server| !matches!(sockets.try_send(&query.packet(), *server), Err(problem) if problem.kind() != ErrorKind::WouldBlock));
        let again = (Instant::now() + pause).min(end);
        pause *= 2;
        while let Ok((size, from)) = timeout_at(again.min(end), sockets.receive(&mut buffer)).await {
            // Só do servidor a quem se perguntou, e com o número desta pergunta.
            let Some(at) = servers.iter().position(|server| *server == from) else { continue };
            if let Some(address) = query.read(&buffer[..size]) {
                servers.remove(at);
                seen.push(address);
                end = end.min(Instant::now() + OTHER);
            }
            if servers.is_empty() {
                break;
            }
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use tokio::net::UdpSocket;

    use super::*;

    /// Um servidor de ensaio que, antes da resposta certa, manda lixo e uma resposta a outra pergunta.
    async fn server(answers: bool) -> SocketAddr {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = socket.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buffer = [0; 100];
            while let Ok((20, from)) = socket.recv_from(&mut buffer).await {
                let reply = |id: &[u8]| [&[1, 1, 0, 12, 0x21, 0x12, 0xa4, 0x42][..], id, &[0, 0x20, 0, 8, 0, 1, 0x21, 0x12, 0xe1, 0x12, 0xa6, 0x43]].concat();
                socket.send_to(b"lixo", from).await.unwrap();
                socket.send_to(&reply(&[9; 12]), from).await.unwrap();
                if answers {
                    // Outro socket a responder pelo servidor não vale.
                    UdpSocket::bind("127.0.0.1:0").await.unwrap().send_to(&reply(&buffer[8..20]), from).await.unwrap();
                    let mut right = reply(&buffer[8..20]);
                    right[26] ^= 0x10;
                    socket.send_to(&right, from).await.unwrap();
                }
            }
        });
        address
    }

    #[tokio::test]
    async fn only_the_asked_server_is_believed() {
        let sockets = Sockets::open(&|_| true).unwrap();
        let near = ["192.0.2.9".parse().unwrap(), "127.0.0.1".parse().unwrap(), "169.254.0.1".parse().unwrap()];
        let found = gather(&sockets, &server(true).await.to_string(), &near).await;
        let port = sockets.port(&near[0]).unwrap();
        assert_eq!((found.addresses, found.seen), (vec!["192.0.2.1:4096".parse().unwrap(), SocketAddr::new(near[0], port)], true));
        let none = gather(&sockets, &server(false).await.to_string(), &near[..1]).await;
        assert_eq!((none.addresses.len(), none.seen), (1, false));
        assert!(!gather(&sockets, "", &near).await.seen);
    }
}
