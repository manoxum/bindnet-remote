use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::origins::Origins;
use super::{Connected, PORT, gateway, interfaces, path};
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

pub async fn serve(listener: TcpListener, secrets: Secrets, doors: Doors, connected: impl Fn(Connected) + Clone + Send + 'static) {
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
            if let Ok(Some(link)) = accept(stream, secrets, doors).await {
                connected(link);
            }
        });
    }
}

async fn spoke(stream: &TcpStream) -> bool {
    matches!(timeout(FIRST_BYTES, stream.peek(&mut [0])).await, Ok(Ok(1)))
}

/// `None` se foi o painel a pedir uma ligação, que já ficou entregue.
async fn accept(stream: TcpStream, secrets: Secrets, doors: Doors) -> Result<Option<Connected>> {
    tune(&stream);
    let (local, remote) = (stream.local_addr()?.ip().to_canonical(), stream.peer_addr()?.ip().to_canonical());
    let ends = Some((udp::plain(stream.local_addr()?), udp::plain(stream.peer_addr()?)));
    let find = |id: &[u8; 16]| secrets.lock().unwrap().iter().find(|secret| secret.id == *id).cloned();
    if interfaces::is_virtual(&local) && gateway::announced(&stream).await {
        if entrance::wanted(&stream).await {
            entrance::attend(stream, &doors).await?;
            return Ok(None);
        }
        return gateway::join(stream, find).await.map(Some);
    }
    let (reader, writer, node, _) = conn::accept(Box::new(stream), find).await?;
    let (local_text, remote, medium) = (local.to_string(), remote.to_string(), interfaces::medium_for(&local));
    let ends = ends.filter(|_| medium.kind == "network");
    Ok(Some(Connected { node, reader, writer, medium, path: path(&local_text, &remote), remote, dialed: false, ends, flows: None }))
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
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
