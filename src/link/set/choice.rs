//! Que canal é melhor, e quando vale a pena trocar.
use std::sync::Arc;
use std::time::Duration;

use super::state::State;
use crate::link::Link;

const GAIN: Duration = Duration::from_micros(200);

/// O que o UDP pode demorar a mais do que o TCP ao lado, sem carga, e ainda ser preferido.
const MARGIN: Duration = Duration::from_millis(20);

impl State {
    /// Tempo de resposta que conta para a escolha: o de UDP passa à frente do TCP ao lado, que mede
    /// o mesmo mas pára com cada pacote perdido.
    pub(super) fn rank(&self, link: &Arc<Link>) -> Duration {
        let beside = self.links.iter().find(|other| link.udp && !other.udp && other.alive() && other.medium == link.medium);
        match beside {
            // Comparam-se as melhores medidas: uma só perda na primeira não o deixa de fora.
            Some(tcp) if link.measured().is_some() && link.base() <= tcp.base() * 3 / 2 + MARGIN => link.tail().min(tcp.tail()),
            _ => link.tail(),
        }
    }
}

/// Passar de TCP para o UDP ao lado não espera por ganho, mas nunca corta uma imagem a meio.
pub(super) fn stays(current: &Option<Arc<Link>>, best: &Option<Arc<Link>>, held: bool, watching: bool, settled: bool) -> bool {
    let (Some(current), Some(best)) = (current, best) else { return false };
    // O gateway passa tudo por uma só fila, noutro continente se for preciso: fica só de reserva.
    let direct = best.medium.kind == "p2p" && current.medium.kind == "gateway" && best.measured().is_some();
    let upgrade = direct || best.udp && !current.udp && best.medium == current.medium && !watching;
    current.alive() && !(current.stale() && !best.stale()) && (held || !upgrade) && (held || !settled || !clearly_faster(best.tail(), current.tail()))
}

/// Abaixo de um milissegundo também conta: é aí que o cabo ganha ao hotspot.
fn clearly_faster(a: Duration, b: Duration) -> bool {
    a + GAIN <= b && a * 10 < b * 7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cable_wins_over_the_hotspot_below_a_millisecond() {
        let micros = Duration::from_micros;
        assert!(clearly_faster(micros(400), micros(900)));
        assert!(!clearly_faster(micros(400), micros(550)), "pouco ganho");
        assert!(!clearly_faster(micros(50), micros(200)), "sem diferença que se sinta");
        assert!(!clearly_faster(micros(20_000), micros(25_000)));
    }
}
