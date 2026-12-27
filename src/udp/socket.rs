use std::io::{IoSliceMut, Result};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::ReadBuf;
use tokio::net::UdpSocket;

/// Uma porta escolhida pelo sistema, na placa por onde já passa o canal TCP.
pub fn open(local: IpAddr, scope: u32) -> Result<UdpSocket> {
    let mut address = SocketAddr::new(local, 0);
    if let SocketAddr::V6(v6) = &mut address {
        v6.set_scope_id(scope);
    }
    let socket = Socket::new(Domain::for_address(address), Type::DGRAM, Some(Protocol::UDP))?;
    // Duas placas na mesma rede: sem isto o sistema usava sempre a mesma.
    #[cfg(target_os = "linux")]
    if let Some(name) = crate::net::interfaces::name_of(&local) {
        let _ = socket.bind_device(Some(name.as_bytes()));
    }
    mark(&socket, local.is_ipv4());
    socket.bind(&address.into())?;
    socket.set_nonblocking(true)?;
    UdpSocket::from_std(socket.into())
}

/// A mesma fila de voz do Wi-Fi que o TCP usa, e pacotes que nunca se partem pelo caminho.
fn mark(_socket: &Socket, _v4: bool) {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let set = |level, name, value: libc::c_int| unsafe {
            libc::setsockopt(_socket.as_raw_fd(), level, name, (&raw const value).cast(), size_of_val(&value) as _);
        };
        match _v4 {
            true => {
                set(libc::IPPROTO_IP, libc::IP_TOS, 0xB8);
                set(libc::IPPROTO_IP, libc::IP_MTU_DISCOVER, libc::IP_PMTUDISC_PROBE);
            }
            false => {
                set(libc::IPPROTO_IPV6, libc::IPV6_TCLASS, 0xB8);
                set(libc::IPPROTO_IPV6, libc::IPV6_MTU_DISCOVER, libc::IPV6_PMTUDISC_PROBE);
            }
        }
    }
}

/// Um socket preso a um só endereço: o sistema deita fora o que vier de qualquer outro, antes
/// de chegar ao programa.
#[derive(Debug)]
pub struct Wire {
    socket: UdpSocket,
    remote: SocketAddr,
}

impl Wire {
    pub async fn new(socket: UdpSocket, remote: SocketAddr) -> Result<Arc<Wire>> {
        socket.connect(remote).await?;
        // Quem atende também fala primeiro: uma firewall que só deixa entrar respostas aceita
        // assim o que aí vem. O conteúdo não interessa.
        let _ = socket.try_send(&[0]);
        Ok(Arc::new(Wire { socket, remote }))
    }
}

#[derive(Debug)]
struct Writable(Arc<Wire>);

impl UdpPoller for Writable {
    fn poll_writable(self: Pin<&mut Self>, context: &mut Context) -> Poll<Result<()>> {
        self.0.socket.poll_send_ready(context)
    }
}

impl AsyncUdpSocket for Wire {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Writable(self))
    }

    fn try_send(&self, transmit: &Transmit) -> Result<()> {
        match self.socket.try_send(transmit.contents) {
            Err(problem) if problem.kind() == std::io::ErrorKind::WouldBlock => Err(problem),
            // Um pacote que não saiu é um pacote perdido: o QUIC repete-o.
            _ => Ok(()),
        }
    }

    fn poll_recv(&self, context: &mut Context, buffers: &mut [IoSliceMut], metas: &mut [RecvMeta]) -> Poll<Result<usize>> {
        loop {
            let mut buffer = ReadBuf::new(&mut buffers[0]);
            // «Porta fechada» e semelhantes vêm de um pacote anterior e não acabam nada.
            if ready!(self.socket.poll_recv(context, &mut buffer)).is_ok() {
                let len = buffer.filled().len();
                metas[0] = RecvMeta { addr: self.remote, len, stride: len.max(1), ecn: None, dst_ip: None };
                return Poll::Ready(Ok(1));
            }
        }
    }

    fn local_addr(&self) -> Result<SocketAddr> {
        self.socket.local_addr()
    }

    fn may_fragment(&self) -> bool {
        !cfg!(target_os = "linux")
    }
}
