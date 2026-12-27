//! O ritmo com que o programa de computador copia uma pasta enquanto há uma sessão: blocos de
//! 256 KiB, a recuar com o atraso do controle (`internal/folders/pace.go` em bindnet-desktop).
use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep_until};

use crate::link::{Session, Set};

/// Um bloco de um ficheiro.
pub const BLOCK: usize = 256 << 10;
const SLOWEST: f64 = 262_144.0;
const CAREFUL: f64 = 2_097_152.0;
const FASTEST: f64 = 20_971_520.0;
const SLACK: Duration = Duration::from_millis(8);
const LOOK: Duration = Duration::from_millis(500);

pub struct Copy {
    links: Arc<Set>,
    rate: f64,
    base: Duration,
    free: Instant,
    looked: Instant,
}

impl Copy {
    pub fn new(links: Arc<Set>) -> Copy {
        let now = Instant::now();
        Copy { links, rate: CAREFUL, base: Duration::MAX, free: now, looked: now }
    }

    /// Espera até o próximo bloco poder seguir.
    pub async fn turn(&mut self) {
        if self.looked.elapsed() >= LOOK {
            self.looked = Instant::now();
            self.adjust();
        }
        let at = self.free.max(Instant::now());
        self.free = at + Duration::from_secs_f64(BLOCK as f64 / self.rate);
        sleep_until(at).await;
    }

    fn adjust(&mut self) {
        let Some(latency) = self.links.of(Session::Control).and_then(|link| link.measured()) else { return };
        self.base = self.base.min(latency);
        self.rate = if latency > self.base + SLACK { (self.rate * 0.6).max(SLOWEST) } else { (self.rate * 1.1).min(FASTEST) };
    }
}
