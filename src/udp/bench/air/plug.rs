//! Os sockets que passam por essa rede.
use std::io::{IoSliceMut, Result};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::Air;

/// Um socket ligado a outro por esta rede.
pub struct Plug {
    port: u16,
    out: Arc<Air>,
    to: UnboundedSender<Vec<u8>>,
    arriving: Mutex<UnboundedReceiver<Vec<u8>>>,
}

pub fn address(port: u16) -> SocketAddr {
    ([10, 0, 0, 1], port).into()
}

/// Dois sockets, nas portas 1 e 2.
pub fn plugs(there: &Arc<Air>, back: &Arc<Air>) -> (Arc<Plug>, Arc<Plug>) {
    let ((to_a, a), (to_b, b)) = (unbounded_channel(), unbounded_channel());
    let plug = |port, out: &Arc<Air>, to, arriving| Arc::new(Plug { port, out: out.clone(), to, arriving: Mutex::new(arriving) });
    (plug(1, there, to_b, a), plug(2, back, to_a, b))
}

impl std::fmt::Debug for Plug {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Plug({})", self.port)
    }
}

#[derive(Debug)]
struct Always;

impl UdpPoller for Always {
    fn poll_writable(self: Pin<&mut Self>, _: &mut Context) -> Poll<Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl AsyncUdpSocket for Plug {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Always)
    }

    fn try_send(&self, transmit: &Transmit) -> Result<()> {
        self.out.send(&self.to, transmit.contents);
        Ok(())
    }

    fn poll_recv(&self, context: &mut Context, buffers: &mut [IoSliceMut], metas: &mut [RecvMeta]) -> Poll<Result<usize>> {
        let Some(data) = ready!(self.arriving.lock().unwrap().poll_recv(context)) else { return Poll::Pending };
        buffers[0][..data.len()].copy_from_slice(&data);
        metas[0] = RecvMeta { addr: address(3 - self.port), len: data.len(), stride: data.len(), ecn: None, dst_ip: None };
        Poll::Ready(Ok(1))
    }

    fn local_addr(&self) -> Result<SocketAddr> {
        Ok(address(self.port))
    }

    fn may_fragment(&self) -> bool {
        false
    }
}
