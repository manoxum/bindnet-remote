use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::origins::Origins;
use super::{Connected, PORT, claim, gateway, interfaces, path};
use crate::link::Medium;
use crate::tunnel::entrance::{self, Doors};
use crate::udp;
use crate::wire::conn::{self, Secret};

/// Acordos válidos agora: quem não estiver aqui não entra.
pub type Secrets = Arc<Mutex<Vec<Secret>>>;

/// Apertos de mão a decorrer ao mesmo tempo; o resto espera.
const HANDSHAKES: usize = 16;
/// Ligações aceites que ainda não chegaram ao aperto de mão; acima disto são largadas.
const WAITING: usize = 256;
/// Quanto se espera pelos primeiros bytes de quem ligou: o prazo do aperto de mão.
const FIRST_BYTES: Duration = Duration::from_secs(8);

pub fn bind() -> Result<TcpListener> {
    // Um só socket para IPv4 e IPv6; sem IPv6 no sistema fica só o primeiro.
    let open = |domain, address: SocketAddr| -> std::io::Result<TcpListener> {
        let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
        if domain == Domain::IPV6 {
            socket.set_only_v6(false)?;
        }
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.bind(&address.into())?;
        socket.listen(16)?;
        socket.set_nonblocking(true)?;
        TcpListener::from_std(socket.into())
    };
    open(Domain::IPV6, (Ipv6Addr::UNSPECIFIED, PORT).into())
        .or_else(|_| open(Domain::IPV4, (Ipv4Addr::UNSPECIFIED, PORT).into()))
        .with_context(|| format!("a porta {PORT} já está em uso"))
}

/// Que porta é esta.
#[derive(Clone, Copy, PartialEq)]
pub enum Entry {
    /// A dos outros nós, em todas as placas.
    Network,
    /// A que o `adb reverse` de um cabo USB liga ao app (ver `cable`).
    Cable,
}

pub async fn serve(listener: TcpListener, entry: Entry, secrets: Secrets, doors: Doors, connected: impl Fn(Connected) + Clone + Send + 'static) {
    let (room, waiting, origins) = (Arc::new(Semaphore::new(HANDSHAKES)), Arc::new(Semaphore::new(WAITING)), Origins::default());
    loop {
        let Ok((stream, from)) = listener.accept().await else { continue };
        let Ok(seat) = waiting.clone().try_acquire_owned() else { continue };
        let (secrets, doors, connected, room, origins) = (secrets.clone(), doors.clone(), connected.clone(), room.clone(), origins.clone());
        tokio::spawn(async move {
            // Cada origem espera na sua fila, e só quem já falou ocupa um aperto de mão:
            // ligações caladas não tiram o lugar a outro nó.
            let Some(_place) = origins.enter(from.ip()).await else { return };
            if !spoke(&stream).await {
                return;
            }
            let _permit = room.acquire_owned().await;
            drop(seat);
            if let Ok(Some(link)) = accept(stream, entry, secrets, doors).await {
                connected(link);
            }
        });
    }
}

async fn spoke(stream: &TcpStream) -> bool {
    matches!(timeout(FIRST_BYTES, stream.peek(&mut [0])).await, Ok(Ok(1)))
}

/// `None` se foi o painel a pedir uma ligação, que já ficou entregue.
async fn accept(stream: TcpStream, entry: Entry, secrets: Secrets, doors: Doors) -> Result<Option<Connected>> {
    tune(&stream);
    let (local, remote) = (stream.local_addr()?.ip().to_canonical(), stream.peer_addr()?.ip().to_canonical());
    let ends = Some((udp::plain(stream.local_addr()?), udp::plain(stream.peer_addr()?)));
    let find = |id: &[u8; 16]| secrets.lock().unwrap().iter().find(|secret| secret.id == *id).cloned();
    let seen = if entry == Entry::Cable {
        cable::medium()
    } else {
        let all = interfaces::read().await;
        if interfaces::is_virtual(&all, &local) && gateway::announced(&stream).await {
            if entrance::wanted(&stream).await {
                entrance::attend(stream, &doors).await?;
                return Ok(None);
            }
            return gateway::join(stream, find).await.map(Some);
        }
        // Ninguém emparelhado está neste computador: quem chega assim foi trazido por outro programa.
        ensure!(!local.is_loopback(), "ligação do próprio computador");
        interfaces::medium_between(&all, &local, &remote)
    };
    let (reader, writer, node, said) = conn::accept(Box::new(stream), find).await?;
    let medium = claim::settle(said, seen)?;
    let reader = conn::confirmed(reader).await?;
    let ends = ends.filter(|_| carries_udp(&medium, entry));
    let (local, remote) = (local.to_string(), remote.to_string());
    Ok(Some(Connected { node, reader, writer, medium, path: path(&local, &remote), remote, dialed: false, ends, flows: None }))
}

/// Qualquer rede leva UDP, também a que passa por um cabo USB; o túnel do adb não.
pub fn carries_udp(medium: &Medium, entry: Entry) -> bool {
    entry == Entry::Network && matches!(medium.kind, "network" | "usb")
}

/// Pouco no núcleo: o que ainda não saiu espera na nossa fila, onde as teclas passam à
/// frente. A marca põe os pacotes na fila de voz do Wi-Fi.
pub fn tune(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        use libc::TCP_NOTSENT_LOWAT;
        use std::os::fd::AsRawFd;
        // A libc ainda não a traz para o macOS (netinet/tcp.h).
        #[cfg(target_os = "macos")]
        const TCP_NOTSENT_LOWAT: libc::c_int = 0x201;
        let set = |level, name, value: libc::c_int| unsafe {
            libc::setsockopt(stream.as_raw_fd(), level, name, (&raw const value).cast(), size_of_val(&value) as _);
        };
        set(libc::IPPROTO_TCP, TCP_NOTSENT_LOWAT, 16 << 10);
        set(libc::IPPROTO_IP, libc::IP_TOS, 0xB8);
        // Num socket IPv4 falha e não faz diferença; em IPv6 a de cima não conta.
        set(libc::IPPROTO_IPV6, libc::IPV6_TCLASS, 0xB8);
    }
}

pub mod cable;
#[cfg(all(test, target_os = "linux"))]
mod tests;
