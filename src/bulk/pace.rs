use std::time::Duration;

use tokio::time::Instant;

/// O bloco mais pequeno que se envia; o recetor recusa menos do que isto a meio do ficheiro.
pub(super) const MIN: usize = 4 << 10;
const CHUNK: usize = 64 << 10;
/// Num canal partilhado com o controle, um bloco não pode atrasar mais do que isto.
const SHARED_DELAY: Duration = Duration::from_millis(8);
/// Por perto mede-se em décimas: oito milissegundos eram várias vezes o que o canal demora.
const NEAR_DELAY: Duration = Duration::from_millis(4);
const CABLE_DELAY: Duration = Duration::from_millis(1);
/// Num canal livre, o que está em trânsito sai depressa se o controle voltar.
const FREE_DELAY: Duration = Duration::from_millis(40);
const MAX_WINDOW: usize = 4 << 20;
const MAX_SHARED: usize = 256 << 10;
/// Parte do tempo em que o canal partilhado pode estar ocupado com ficheiros.
const OCCUPIED: f64 = 0.6;

/// Decide quanto pôr em trânsito num canal e quando, a partir do atraso de cada confirmação
/// em relação ao canal vazio.
pub struct Pace {
    window: usize,
    shared: usize,
    resume: Option<Instant>,
    /// Já houve atraso: deixa de crescer a dobrar.
    settled: bool,
    /// Só se encolhe uma vez por janela.
    shrunk: Option<Instant>,
    /// O atraso que se admite com o controle no mesmo canal.
    patience: Duration,
}

impl Pace {
    pub fn new() -> Pace {
        Pace { window: 2 * CHUNK, shared: MIN, resume: None, settled: false, shrunk: None, patience: SHARED_DELAY }
    }

    /// Para um canal deste meio.
    pub fn on(kind: &str) -> Pace {
        let patience = match kind {
            "usb" => CABLE_DELAY,
            "network" => NEAR_DELAY,
            _ => SHARED_DELAY,
        };
        Pace { patience, ..Pace::new() }
    }

    /// Tamanho do próximo bloco; `None` é para esperar.
    pub fn next(&self, shared: bool, in_flight: usize) -> Option<usize> {
        if shared {
            let resting = self.resume.is_some_and(|at| Instant::now() < at);
            return (in_flight == 0 && !resting).then_some(self.shared);
        }
        (in_flight < self.window).then(|| (self.window / 4).clamp(MIN, CHUNK))
    }

    pub fn acked(&mut self, shared: bool, size: usize, sent: Instant, base: Duration) {
        let took = sent.elapsed();
        let delay = took.saturating_sub(base);
        if shared {
            if delay > self.patience {
                self.shared = (self.shared / 2).max(MIN);
            } else if delay < self.patience / 2 && size >= self.shared {
                self.shared = (self.shared + MIN).min(MAX_SHARED);
            }
            // O bloco ocupa o canal durante `delay`; o resto de `took` já foi tempo livre.
            self.resume = Some(sent + delay.div_f64(OCCUPIED).max(took));
            return;
        }
        if delay > FREE_DELAY {
            self.settled = true;
            if self.shrunk.is_none_or(|at| sent > at) {
                self.window = (self.window * 3 / 4).max(MIN);
                self.shrunk = Some(Instant::now());
            }
        } else if self.settled {
            self.window = (self.window + size * size / self.window + 1).min(MAX_WINDOW);
        } else {
            self.window = (self.window + size).min(MAX_WINDOW);
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::advance;

    use super::*;

    /// O bloco cresce até ao atraso que o meio admite, num canal de 30 MB/s.
    #[tokio::test(start_paused = true)]
    async fn a_shared_cable_takes_smaller_blocks() {
        let mut sizes = vec![];
        for kind in ["usb", "network", "p2p"] {
            let mut pace = Pace::on(kind);
            for _ in 0..200 {
                let size = pace.next(true, 0).unwrap();
                let sent = Instant::now();
                advance(Duration::from_secs_f64(size as f64 / 30e6)).await;
                pace.acked(true, size, sent, Duration::ZERO);
                assert!(sent.elapsed() <= pace.patience, "{kind}: {size}");
                advance(Duration::from_millis(20)).await;
            }
            sizes.push(pace.shared);
        }
        assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2] && sizes[0] > MIN, "{sizes:?}");
    }
}
