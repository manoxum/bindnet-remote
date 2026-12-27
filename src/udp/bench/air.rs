//! Uma rede em tempo simulado, ao pacote: débito, fila, atraso, variação e perdas. O TCP e o UDP
//! que nela passam sofrem o mesmo.
use std::io::{IoSliceMut, Result};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until};

#[derive(Clone, Copy)]
pub struct Net {
    pub kbps: f64,
    pub one_way_ms: f64,
    /// Percentagem de pacotes perdidos e quantos seguidos, em média.
    pub loss: f64,
    pub burst: f64,
    pub jitter_ms: f64,
}

/// O que a rede guarda antes de deitar fora: um ponto de acesso doméstico guarda mais ou menos isto.
const QUEUE: Duration = Duration::from_millis(120);
/// IP e UDP (no TCP, com as opções habituais, seriam mais 24).
const HEAD: usize = 28;

struct Way {
    free: Instant,
    last: Instant,
    dice: u64,
    losing: bool,
}

/// Um sentido da rede.
pub struct Air {
    net: Net,
    way: Mutex<Way>,
    parcels: UnboundedSender<(Instant, UnboundedSender<Vec<u8>>, Vec<u8>)>,
}

impl Air {
    pub fn new(net: Net, seed: u64) -> Arc<Air> {
        let (parcels, mut waiting) = unbounded_channel::<(Instant, UnboundedSender<Vec<u8>>, Vec<u8>)>();
        tokio::spawn(async move {
            while let Some((at, to, data)) = waiting.recv().await {
                sleep_until(at).await;
                let _ = to.send(data);
            }
        });
        let now = Instant::now();
        Arc::new(Air { net, way: Mutex::new(Way { free: now, last: now, dice: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, losing: false }), parcels })
    }

    fn send(&self, to: &UnboundedSender<Vec<u8>>, data: &[u8]) {
        let (net, now, mut way) = (self.net, Instant::now(), self.way.lock().unwrap());
        if way.free > now + QUEUE {
            return;
        }
        way.free = way.free.max(now) + Duration::from_secs_f64((data.len() + HEAD) as f64 * 8.0 / 1000.0 / net.kbps);
        // Em rajadas: entra-se e sai-se de um mau bocado, com a média pedida.
        let leave = 1.0 / net.burst.max(1.0);
        let enter = leave * net.loss / (100.0 - net.loss);
        way.losing = if way.losing { way.roll() > leave } else { way.roll() < enter };
        if way.losing {
            return;
        }
        // Quase sempre pouco; de vez em quando o rádio pára e tudo espera.
        let late = if way.roll() < 0.01 { 2.0 + 2.0 * way.roll() } else { 0.3 * way.roll() };
        way.last = way.last.max(way.free + Duration::from_secs_f64((net.one_way_ms + net.jitter_ms * late) / 1000.0));
        let _ = self.parcels.send((way.last, to.clone(), data.to_vec()));
    }
}

impl Way {
    fn roll(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 11) as f64 / (1u64 << 53) as f64
    }
}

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
