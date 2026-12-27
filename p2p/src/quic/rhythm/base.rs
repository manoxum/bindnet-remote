//! O que se mede: uma volta de cada vez, e quanto demora o percurso com a rede vazia.
use std::time::{Duration, Instant};

const SPAN: Duration = Duration::from_secs(10);

/// O mínimo dos últimos segundos, porque a rota muda.
#[derive(Clone)]
pub struct Base {
    since: Instant,
    now: Duration,
    before: Duration,
}

impl Base {
    pub fn new(since: Instant) -> Base {
        Base { since, now: Duration::MAX, before: Duration::MAX }
    }

    /// `true` se há um bom bocado que não se vê a rede vazia: a medida antiga está a acabar.
    pub fn learn(&mut self, at: Instant, took: Duration) -> bool {
        self.now = self.now.min(took);
        if at.saturating_duration_since(self.since) < SPAN {
            return false;
        }
        let stale = self.now > self.get() + Duration::from_micros(500);
        (self.since, self.before, self.now) = (at, self.now, Duration::MAX);
        stale
    }

    pub fn get(&self) -> Duration {
        self.now.min(self.before)
    }
}

/// O que se viu desde a última mudança.
#[derive(Clone)]
pub struct Round {
    pub since: Instant,
    pub least: Duration,
    pub count: u32,
    pub acked: u64,
    pub lost: u64,
    /// O máximo que esteve em trânsito.
    pub peak: u64,
}

impl Round {
    pub fn new(since: Instant) -> Round {
        Round { since, least: Duration::MAX, count: 0, acked: 0, lost: 0, peak: 0 }
    }
}
