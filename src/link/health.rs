use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::{Instant, sleep};

/// De quanto em quanto se mede um canal parado, e quando se dá por caído.
pub struct Rhythm {
    rest: Duration,
    pub dead: Duration,
}

pub const CONTROL: Rhythm = Rhythm { rest: Duration::from_secs(1), dead: Duration::from_secs(5) };
pub const SERVICES: Rhythm = Rhythm { rest: Duration::from_secs(10), dead: Duration::from_secs(25) };
/// Serviços entre computadores: há o gateway para onde passar, e um pedido à espera de resposta
/// não envia nada que mostre a queda.
pub const COMPUTERS: Rhythm = Rhythm { rest: Duration::from_secs(2), dead: Duration::from_secs(10) };
/// Em uso, uma queda nota-se depressa.
const PING_BUSY: Duration = Duration::from_millis(200);
const BUSY: Duration = Duration::from_secs(3);
/// Um ping sem resposta há este tempo: o canal perde a vez para um que responda; só se
/// fecha muito depois, para um soluço não obrigar a ligar de novo.
pub const STALE_AFTER: Duration = Duration::from_millis(500);
/// Ainda não se troca de canal, mas também não se culpa a qualidade da imagem.
pub const SILENT_AFTER: Duration = Duration::from_millis(150);
/// Até à primeira medição, um canal não é preferido.
pub const UNKNOWN: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Timing {
    rtt: Option<Duration>,
    base: Duration,
}

/// As medidas de um canal e há quanto tempo não responde.
pub struct Health {
    pub rhythm: Rhythm,
    timing: Mutex<Timing>,
    started: Instant,
    /// O ping mais antigo desde a última moldura recebida, em microssegundos (0 = nenhum).
    asked: AtomicU64,
    /// Última vez que se enviou algo útil, em microssegundos.
    used: AtomicU64,
    /// Última vez que se enviou som, em microssegundos.
    played: AtomicU64,
}

impl Health {
    pub fn new(rhythm: Rhythm) -> Health {
        Health { rhythm, timing: Mutex::default(), started: Instant::now(), asked: AtomicU64::new(0), used: AtomicU64::new(0), played: AtomicU64::new(0) }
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
        while asked.elapsed() < if self.in_use() { PING_BUSY } else { self.rhythm.rest } {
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

    pub fn measure(&self, data: &[u8]) {
        let Ok(sent) = data.try_into().map(u64::from_be_bytes) else { return };
        let Some(sample) = self.started.elapsed().checked_sub(Duration::from_micros(sent)) else { return };
        let mut timing = self.timing.lock().unwrap();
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

    pub fn base(&self) -> Duration {
        self.timing.lock().unwrap().base
    }
}
