use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::{Instant, sleep};

pub mod record;
mod rhythm;
mod window;

use rhythm::{BUSY, PARKED, PING_BUSY, YOUNG};
pub use rhythm::{COMPUTERS, CONTROL, Rhythm, SERVICES, SILENT_AFTER, STALE_AFTER, UNKNOWN};
pub use window::Spread;
use window::Window;

#[derive(Default)]
struct Timing {
    rtt: Option<Duration>,
    base: Duration,
    window: Window,
}

/// As medidas de um canal e há quanto tempo não responde.
pub struct Health {
    rhythm: Rhythm,
    timing: Mutex<Timing>,
    started: Instant,
    /// O ping mais antigo desde a última moldura recebida, em microssegundos (0 = nenhum).
    asked: AtomicU64,
    /// Última vez que se enviou algo útil, em microssegundos.
    used: AtomicU64,
    /// Última vez que se enviou som, em microssegundos.
    played: AtomicU64,
    /// Os dois lados sabem deixá-lo de reserva sem medidas.
    parks: AtomicBool,
    parked: AtomicBool,
}

impl Health {
    pub fn new(rhythm: Rhythm) -> Health {
        let never = || AtomicU64::new(0);
        let (parks, parked) = (AtomicBool::new(false), AtomicBool::new(false));
        Health { rhythm, timing: Mutex::default(), started: Instant::now(), asked: never(), used: never(), played: never(), parks, parked }
    }

    /// Tempo sem notícias ao fim do qual se dá por caído.
    pub fn dead(&self) -> Duration {
        if self.parks.load(Ordering::Relaxed) { PARKED.dead } else { self.rhythm.dead }
    }

    /// Só leva serviços.
    pub fn services(&self) -> bool {
        self.rhythm.dead != CONTROL.dead
    }

    pub fn may_park(&self) {
        self.parks.store(true, Ordering::Relaxed);
    }

    /// Fica de reserva, ou volta ao ativo; `true` se voltou agora.
    pub fn park(&self, on: bool) -> bool {
        let on = on && self.parks.load(Ordering::Relaxed);
        self.parked.swap(on, Ordering::Relaxed) && !on
    }

    fn pause(&self) -> Duration {
        if self.parked.load(Ordering::Relaxed) {
            return PARKED.rest;
        }
        let young = !self.services() && self.spread().is_some_and(|spread| spread.samples < YOUNG);
        if young || self.in_use() { PING_BUSY } else { self.rhythm.rest }
    }

    fn now(&self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }

    fn recent(&self, at: &AtomicU64) -> bool {
        let at = at.load(Ordering::Relaxed);
        at > 0 && self.now().saturating_sub(at) < BUSY.as_micros() as u64
    }

    fn in_use(&self) -> bool {
        self.recent(&self.used)
    }

    /// Leva som agora.
    pub fn playing(&self) -> bool {
        self.recent(&self.played)
    }

    pub fn played(&self) {
        self.played.store(self.now().max(1), Ordering::Relaxed);
    }

    /// Espera até à próxima medida; se o canal passar a ser usado a meio, aperta logo.
    pub async fn rest(&self) {
        let asked = Instant::now();
        while asked.elapsed() < self.pause() {
            sleep(PING_BUSY).await;
        }
    }

    /// Conteúdo de um ping que parte agora.
    pub fn ask(&self) -> [u8; 8] {
        let now = self.now();
        let _ = self.asked.compare_exchange(0, now.max(1), Ordering::Relaxed, Ordering::Relaxed);
        now.to_be_bytes()
    }

    pub fn answered(&self) {
        self.asked.store(0, Ordering::Relaxed);
    }

    pub fn used(&self) {
        self.used.store(self.now().max(1), Ordering::Relaxed);
    }

    /// Há quanto tempo se espera por qualquer resposta.
    pub fn waiting(&self) -> Duration {
        let asked = self.asked.load(Ordering::Relaxed);
        Duration::from_micros(if asked > 0 { self.now().saturating_sub(asked) } else { 0 })
    }

    pub fn measure(&self, data: &[u8], label: &str) {
        let Ok(sent) = data.try_into().map(u64::from_be_bytes) else { return };
        let Some(sample) = self.started.elapsed().checked_sub(Duration::from_micros(sent)) else { return };
        record::add(label, sample, self.in_use());
        let mut timing = self.timing.lock().unwrap();
        timing.window.add(sample);
        match timing.rtt {
            None => (timing.rtt, timing.base) = (Some(sample), sample),
            Some(rtt) => {
                timing.rtt = Some((rtt * 7 + sample) / 8);
                // Sobe devagar: a rota pode ter mudado.
                timing.base = if sample < timing.base { sample } else { (timing.base * 63 + sample) / 64 };
            }
        }
    }

    pub fn rtt(&self) -> Option<Duration> {
        self.timing.lock().unwrap().rtt
    }

    pub fn spread(&self) -> Option<Spread> {
        self.timing.lock().unwrap().window.spread()
    }

    pub fn base(&self) -> Duration {
        self.timing.lock().unwrap().base
    }
}
