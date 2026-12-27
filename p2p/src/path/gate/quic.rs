//! O que a biblioteca QUIC vê da porta: um socket UDP como outro qualquer.
use std::io::{ErrorKind, IoSliceMut, Result};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};

use super::Gate;
use crate::path::socket::MAY_FRAGMENT;
use crate::path::writable::Writable;

/// A biblioteca trata tudo por endereços IPv6; aqui dentro usa-se o verdadeiro.
fn mapped(address: SocketAddr) -> SocketAddr {
    match address {
        SocketAddr::V4(v4) => (v4.ip().to_ipv6_mapped(), v4.port()).into(),
        v6 => v6,
    }
}

pub(super) fn plain(address: SocketAddr) -> SocketAddr {
    SocketAddr::new(address.ip().to_canonical(), address.port())
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Gate")
    }
}

impl AsyncUdpSocket for Gate {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Writable::new(move || {
            let gate = self.clone();
            Box::pin(async move { gate.sockets.writable(gate.name.get().map(|name| gate.way(*name))).await })
        }))
    }

    fn try_send(&self, transmit: &Transmit) -> Result<()> {
        let to = plain(transmit.destination);
        self.sent(to);
        match self.sockets.send_batch(transmit.contents, transmit.segment_size, self.way(to)) {
            Err(problem) if problem.kind() == ErrorKind::WouldBlock => Err(problem),
            // Um pacote que não saiu é um pacote perdido: o QUIC repete-o.
            _ => Ok(()),
        }
    }

    fn poll_recv(&self, context: &mut Context, buffers: &mut [IoSliceMut], metas: &mut [RecvMeta]) -> Poll<Result<usize>> {
        // O próprio tokio devolve a vez ao fim de muitos seguidos: uma enxurrada não prende o fio.
        loop {
            let (len, from) = ready!(self.sockets.poll_receive(context, &mut buffers[0]));
            if len > 0
                && let Some(name) = self.admit(from, &buffers[0][..len])
            {
                metas[0] = RecvMeta { addr: mapped(name), len, stride: len, ecn: None, dst_ip: None };
                return Poll::Ready(Ok(1));
            }
        }
    }

    fn local_addr(&self) -> Result<SocketAddr> {
        self.sockets.local_addr().map(mapped)
    }

    fn max_transmit_segments(&self) -> usize {
        self.sockets.most()
    }

    fn may_fragment(&self) -> bool {
        MAY_FRAGMENT
    }
}
