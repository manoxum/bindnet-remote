use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::Instant;

mod carry;

pub use carry::Carry;

/// De quanto em quanto se faz a conta: menos do que isto saltava demais para se ler.
const WINDOW: Duration = Duration::from_millis(900);

/// Débito de um canal, em kbit/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    pub sent: u64,
    pub received: u64,
    /// O máximo que já se viu passar, num sentido.
    pub best: u64,
}

struct Sample {
    at: Instant,
    sent: u64,
    received: u64,
    rate: Rate,
}

/// Conta o que passa por um canal.
pub struct Meter {
    sent: AtomicU64,
    received: AtomicU64,
    last: Mutex<Sample>,
}

impl Meter {
    pub fn new() -> Meter {
        Meter {
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
            last: Mutex::new(Sample { at: Instant::now(), sent: 0, received: 0, rate: Rate::default() }),
        }
    }

    pub fn sent(&self, bytes: usize) {
        self.sent.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    pub fn received(&self, bytes: usize) {
        self.received.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    pub fn passed(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    pub fn rate(&self) -> Rate {
        let mut last = self.last.lock().unwrap();
        let elapsed = last.at.elapsed();
        if elapsed >= WINDOW {
            let (sent, received) = (self.sent.load(Ordering::Relaxed), self.received.load(Ordering::Relaxed));
            let speed = |now: u64, before: u64| rounded(((now - before) as f64 * 8.0 / 1000.0 / elapsed.as_secs_f64()) as u64);
            let (up, down) = (speed(sent, last.sent), speed(received, last.received));
            let rate = Rate { sent: up, received: down, best: last.rate.best.max(up).max(down) };
            *last = Sample { at: Instant::now(), sent, received, rate };
        }
        last.rate
    }
}

/// Dois algarismos chegam para ler, e um canal parado (só com medidas) fica em zero.
fn rounded(kbps: u64) -> u64 {
    match kbps {
        0..8 => 0,
        8..100 => kbps,
        _ => {
            let step = 10u64.pow(kbps.ilog10() - 1);
            (kbps + step / 2) / step * step
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn counts_what_passed_in_the_last_window() {
        let meter = Meter::new();
        meter.sent(1_250_000);
        meter.received(400);
        assert_eq!(meter.rate(), Rate::default());
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(meter.rate(), Rate { sent: 10_000, received: 0, best: 10_000 });
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(meter.rate(), Rate { sent: 0, received: 0, best: 10_000 });
        assert_eq!((rounded(7), rounded(99), rounded(12_345)), (0, 99, 12_000));
    }
}
