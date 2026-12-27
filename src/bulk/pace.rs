use std::time::Duration;

use tokio::time::Instant;

use crate::link::Link;

/// O bloco mais pequeno que se envia; o recetor recusa menos do que isto a meio do ficheiro.
pub(super) const MIN: usize = 4 << 10;
const CHUNK: usize = 64 << 10;
/// Num canal partilhado com o controle, um bloco não pode atrasar mais do que isto.
const SHARED_DELAY: Duration = Duration::from_millis(8);
/// Por perto mede-se em décimas: oito milissegundos eram várias vezes o que o canal demora.
const NEAR_DELAY: Duration = Duration::from_millis(4);
const HOTSPOT_DELAY: Duration = Duration::from_micros(400);
const CABLE_DELAY: Duration = Duration::from_micros(200);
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
    fn new() -> Pace {
        Pace { window: 2 * CHUNK, shared: MIN, resume: None, settled: false, shrunk: None, patience: SHARED_DELAY }
    }

    /// Para este canal.
    pub fn on(link: &Link) -> Pace {
        let patience = match link.medium.kind {
            "usb" => CABLE_DELAY,
            _ if link.is_hotspot() => HOTSPOT_DELAY,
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
    use crate::link::Medium;

    fn link(kind: &'static str, hotspot: bool) -> std::sync::Arc<Link> {
        let link = Link::new(Medium { kind, name: kind.into() }, kind.into(), kind.into(), true);
        link.through_hotspot(hotspot);
        link
    }

    /// O bloco cresce até ao atraso que o meio admite, num canal de 30 MB/s: um gesto espera por ele.
    #[tokio::test(start_paused = true)]
    async fn a_shared_link_only_delays_what_its_medium_allows() {
        for (kind, hotspot, most) in [("usb", false, 200), ("network", true, 400), ("network", false, 4000), ("p2p", false, 8000)] {
            let mut pace = Pace::on(&link(kind, hotspot));
            for _ in 0..200 {
                let size = pace.next(true, 0).unwrap();
                let sent = Instant::now();
                advance(Duration::from_secs_f64(size as f64 / 30e6)).await;
                pace.acked(true, size, sent, Duration::ZERO);
                assert!(sent.elapsed() <= Duration::from_micros(most), "{kind}: {size}");
                advance(Duration::from_millis(20)).await;
            }
            // E usa o que lhe é dado, sem ficar no mínimo onde há folga.
            assert!(most < 1000 || pace.shared > 4 * MIN, "{kind}: {}", pace.shared);
        }
    }
}
