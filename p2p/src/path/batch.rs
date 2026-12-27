//! Vários pacotes numa só chamada ao sistema, que os separa. Sem isto cada pacote de uma imagem
//! custava uma chamada, e o fio que os envia é o mesmo que leva os gestos.
use std::io::{ErrorKind, Result};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::net::UdpSocket;

/// Menos do que a biblioteca QUIC larga de uma vez: não se faz fila maior no router por causa disto.
#[cfg(any(target_os = "linux", target_os = "android"))]
const MOST: usize = 8;

#[derive(Debug)]
pub struct Batch(AtomicUsize);

impl Batch {
    pub fn new(socket: &UdpSocket) -> Batch {
        Batch(AtomicUsize::new(system::most(socket)))
    }

    /// Quantos pacotes cabem numa chamada.
    pub fn most(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    /// Envia `data`, partido de `each` em `each` bytes. `to`: `None` num socket já ligado ao outro lado.
    pub fn send(&self, socket: &UdpSocket, data: &[u8], each: Option<usize>, to: Option<SocketAddr>) -> Result<()> {
        let one = |data: &[u8]| match to {
            Some(to) => socket.try_send_to(data, to).map(drop),
            None => socket.try_send(data).map(drop),
        };
        let Some(each) = each.filter(|each| (1..data.len()).contains(each)) else { return one(data) };
        if self.most() > 1 {
            match system::send(socket, data, each, to) {
                Err(problem) if problem.kind() != ErrorKind::WouldBlock => self.0.store(1, Ordering::Relaxed),
                done => return done,
            }
        }
        // Esta placa não sabe: vai um a um, e daqui em diante já nem se pedem juntos.
        data.chunks(each).try_for_each(one)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod system {
    use std::io::Error;
    use std::os::fd::AsRawFd;

    use socket2::SockAddr;
    use tokio::io::Interest;

    use super::*;

    /// `UDP_SEGMENT`; a libc não a traz para o Android (netinet/udp.h).
    const SEGMENT: libc::c_int = 103;

    /// Um sistema antigo ignorava o pedido e juntava os pacotes num só: pergunta-se primeiro.
    pub fn most(socket: &UdpSocket) -> usize {
        let none: libc::c_int = 0;
        let known = unsafe { libc::setsockopt(socket.as_raw_fd(), libc::SOL_UDP, SEGMENT, (&raw const none).cast(), size_of_val(&none) as _) };
        if known == 0 { MOST } else { 1 }
    }

    #[repr(C)]
    union Space {
        _aligned: libc::cmsghdr,
        bytes: [u8; 64],
    }

    pub fn send(socket: &UdpSocket, data: &[u8], each: usize, to: Option<SocketAddr>) -> Result<()> {
        let (name, mut space) = (to.map(SockAddr::from), Space { bytes: [0; 64] });
        let mut parts = libc::iovec { iov_base: data.as_ptr().cast_mut().cast(), iov_len: data.len() };
        // SAFETY: tudo o que a mensagem aponta vive até ao fim desta função, e o sistema só o lê.
        unsafe {
            let mut message: libc::msghdr = std::mem::zeroed();
            (message.msg_iov, message.msg_iovlen) = (&raw mut parts, 1);
            if let Some(name) = &name {
                (message.msg_name, message.msg_namelen) = (name.as_ptr().cast_mut().cast(), name.len());
            }
            message.msg_control = (&raw mut space).cast();
            message.msg_controllen = libc::CMSG_SPACE(size_of::<u16>() as _) as _;
            let head = libc::CMSG_FIRSTHDR(&message);
            ((*head).cmsg_level, (*head).cmsg_type) = (libc::SOL_UDP, SEGMENT);
            (*head).cmsg_len = libc::CMSG_LEN(size_of::<u16>() as _) as _;
            libc::CMSG_DATA(head).cast::<u16>().write_unaligned(each as u16);
            socket.try_io(Interest::WRITABLE, || match libc::sendmsg(socket.as_raw_fd(), &message, 0) {
                0.. => Ok(()),
                _ => Err(Error::last_os_error()),
            })
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
mod system {
    use super::*;

    pub fn most(_: &UdpSocket) -> usize {
        1
    }

    pub fn send(_: &UdpSocket, _: &[u8], _: usize, _: Option<SocketAddr>) -> Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn packets_sent_together_arrive_apart() {
        let (from, to) = (UdpSocket::bind("127.0.0.1:0").await.unwrap(), UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (target, data): (_, Vec<u8>) = (to.local_addr().unwrap(), (0..2500u32).map(|n| n as u8).collect());
        let batch = Batch::new(&from);
        for (most, connected) in [(batch.most(), false), (1, false), (batch.most(), true)] {
            batch.0.store(most, Ordering::Relaxed);
            if connected {
                from.connect(target).await.unwrap();
            }
            from.writable().await.unwrap();
            batch.send(&from, &data, Some(1200), (!connected).then_some(target)).unwrap();
            let mut buffer = [0; 4000];
            for part in data.chunks(1200) {
                let size = to.recv(&mut buffer).await.unwrap();
                assert_eq!(&buffer[..size], part);
            }
        }
    }
}
