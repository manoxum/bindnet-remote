//! Uma rede em tempo simulado, ao pacote: débito, fila, atraso, variação e perdas. O TCP e o UDP
//! que nela passam sofrem o mesmo.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until};

mod plug;
mod stall;
pub use plug::{Plug, address, plugs};
use stall::awake;
pub use stall::phones;

#[derive(Clone, Copy)]
pub struct Net {
    pub kbps: f64,
    pub one_way_ms: f64,
    /// Percentagem de pacotes perdidos e quantos seguidos, em média.
    pub loss: f64,
    pub burst: f64,
    pub jitter_ms: f64,
    /// O rádio pára, nos dois sentidos ao mesmo tempo, até este tempo de cada vez (uma por segundo).
    pub stall_ms: f64,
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
    start: Instant,
    /// A mesma nos dois sentidos: o rádio é um só.
    series: u64,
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
        Arc::new(Air {
            net,
            start: now,
            series: seed / 1000,
            way: Mutex::new(Way { free: now, last: now, dice: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, losing: false }),
            parcels,
        })
    }

    fn send(&self, to: &UnboundedSender<Vec<u8>>, data: &[u8]) {
        let (net, now, mut way) = (self.net, Instant::now(), self.way.lock().unwrap());
        // Parado, o que se envia espera; a fila conta-se a partir de quando ele volta.
        let back = |at: Instant| self.start + awake(at - self.start, net.stall_ms, self.series);
        if way.free > back(now) + QUEUE {
            return;
        }
        way.free = back(way.free.max(now)) + Duration::from_secs_f64((data.len() + HEAD) as f64 * 8.0 / 1000.0 / net.kbps);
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
