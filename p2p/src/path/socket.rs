//! Os sockets UDP por onde se sai: um de IPv4 e, havendo, um de IPv6.
use std::io::{Error, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::task::{Context, Poll};

use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::ReadBuf;
use tokio::net::UdpSocket;

use super::batch::Batch;

/// Prepara cada socket antes de se usar; `false` desiste dele (no Android, tira-o da VPN do app).
pub type Prepare<'a> = &'a (dyn Fn(&Socket) -> bool + Send + Sync);

#[derive(Debug)]
pub struct Sockets {
    pub v4: Option<UdpSocket>,
    pub v6: Option<UdpSocket>,
    batch: Batch,
}

impl Sockets {
    pub fn open(prepare: Prepare) -> Result<Sockets> {
        let v4 = open((Ipv4Addr::UNSPECIFIED, 0).into(), prepare);
        let v6 = open((Ipv6Addr::UNSPECIFIED, 0).into(), prepare).ok();
        let any = v4.as_ref().ok().or(v6.as_ref());
        match any.map(Batch::new) {
            Some(batch) => Ok(Sockets { v4: v4.ok(), v6, batch }),
            None => Err(v4.err().unwrap_or_else(|| Error::other("sem socket"))),
        }
    }

    /// O que serve para falar com este endereço.
    pub fn towards(&self, address: &SocketAddr) -> Option<&UdpSocket> {
        if address.is_ipv4() { self.v4.as_ref() } else { self.v6.as_ref() }
    }

    fn all(&self) -> impl Iterator<Item = &UdpSocket> {
        [&self.v4, &self.v6].into_iter().flatten()
    }

    /// Porta deste lado para endereços como `ip`.
    pub fn port(&self, ip: &IpAddr) -> Option<u16> {
        Some(self.towards(&SocketAddr::new(*ip, 0))?.local_addr().ok()?.port())
    }

    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.all().next().ok_or_else(|| Error::other("sem socket"))?.local_addr()
    }

    pub fn try_send(&self, data: &[u8], to: SocketAddr) -> Result<usize> {
        self.towards(&to).ok_or_else(|| Error::other("sem esta família de endereços"))?.try_send_to(data, to)
    }

    /// O mesmo, com vários pacotes de `each` bytes seguidos.
    pub fn send_batch(&self, data: &[u8], each: Option<usize>, to: SocketAddr) -> Result<()> {
        let socket = self.towards(&to).ok_or_else(|| Error::other("sem esta família de endereços"))?;
        self.batch.send(socket, data, each, Some(to))
    }

    pub fn most(&self) -> usize {
        self.batch.most()
    }

    pub async fn writable(&self, to: Option<SocketAddr>) -> Result<()> {
        let chosen = to.and_then(|to| self.towards(&to)).or_else(|| self.all().next());
        chosen.ok_or_else(|| Error::other("sem socket"))?.writable().await
    }

    /// O próximo pacote de qualquer dos dois.
    pub fn poll_receive(&self, context: &mut Context, buffer: &mut [u8]) -> Poll<(usize, SocketAddr)> {
        for socket in self.all() {
            loop {
                let mut filled = ReadBuf::new(buffer);
                match socket.poll_recv_from(context, &mut filled) {
                    Poll::Ready(Ok(from)) => return Poll::Ready((filled.filled().len(), from)),
                    // «Porta fechada» e semelhantes vêm de um pacote anterior e não acabam nada.
                    Poll::Ready(Err(_)) => {}
                    Poll::Pending => break,
                }
            }
        }
        Poll::Pending
    }

    pub async fn receive(&self, buffer: &mut [u8]) -> (usize, SocketAddr) {
        std::future::poll_fn(|context| self.poll_receive(context, buffer)).await
    }
}

fn open(address: SocketAddr, prepare: Prepare) -> Result<UdpSocket> {
    let socket = Socket::new(Domain::for_address(address), Type::DGRAM, Some(Protocol::UDP))?;
    if address.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    mark(&socket, address.is_ipv4());
    if !prepare(&socket) {
        return Err(Error::other("socket recusado"));
    }
    socket.bind(&address.into())?;
    socket.set_nonblocking(true)?;
    UdpSocket::from_std(socket.into())
}

/// A mesma fila de voz do Wi-Fi que o TCP usa, e pacotes que nunca se partem pelo caminho.
pub fn mark(_socket: &Socket, _v4: bool) {
    #[cfg(any(target_os = "linux", target_os = "android"))]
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

/// Os pacotes grandes podem partir-se pelo caminho neste sistema.
pub const MAY_FRAGMENT: bool = !cfg!(any(target_os = "linux", target_os = "android"));
