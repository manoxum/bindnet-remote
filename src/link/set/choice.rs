//! Que canal é melhor, e quando vale a pena trocar.
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::state::State;
use crate::link::{Link, Media, Session};

const GAIN: Duration = Duration::from_micros(200);

/// O que o UDP pode demorar a mais do que o TCP ao lado, sem carga, e ainda ser preferido.
const MARGIN: Duration = Duration::from_millis(20);

/// Depois de trocar por um canal mais rápido, fica-se nele pelo menos isto; se se calar, perde a vez.
const DWELL: Duration = Duration::from_secs(5);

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

    /// Mantém o canal do controle, exceto se caiu, se ficou calado havendo outro, ou se
    /// outro ganha com folga e não há nada premido (entre dois canais perdia-se a ordem das teclas).
    fn control(&mut self) -> Option<Arc<Link>> {
        let media = self.agreed().control;
        if self.control.as_ref().is_some_and(|current| current.silent()) {
            self.park();
        }
        let best = self.best(&self.control, media);
        if self.control.as_ref().is_some_and(|current| media.has(current.medium.kind)) && self.stays(&self.control, &best, !self.held.is_empty()) {
            return self.control.clone();
        }
        if let Some(old) = std::mem::replace(&mut self.control, best) {
            if old.alive() && !old.stale() {
                self.moved = Some(Instant::now());
            }
            self.switch.leave(&old);
        }
        if let Some(link) = &self.control {
            self.switch.enter(link, self.held.iter().copied());
        }
        self.control.clone()
    }

    /// Com os mesmos meios, o monitor extra segue o canal do controle.
    pub fn choose(&mut self, session: Session) -> Option<Arc<Link>> {
        let agreed = self.agreed();
        if session == Session::Control || agreed.control == agreed.display {
            return self.control();
        }
        let best = self.best(&self.display, agreed.display);
        if !(self.display.as_ref().is_some_and(|current| agreed.display.has(current.medium.kind)) && self.stays(&self.display, &best, false)) {
            self.display = best;
        }
        self.display.clone()
    }

    fn settled(&self) -> bool {
        self.moved.is_none_or(|at| at.elapsed() > DWELL)
    }

    /// O que ganhou a prova ao canal em uso ou, sem ela, o primeiro da lista.
    fn best(&self, current: &Option<Arc<Link>>, media: Media) -> Option<Arc<Link>> {
        let fit = |link: &Arc<Link>| self.carries(link, media) && !self.beside_udp(link);
        let won = current.as_ref().and_then(|current| self.trials.winner(current));
        won.filter(|link| link.alive() && !link.stale() && fit(link)).or_else(|| self.alive().into_iter().find(fit))
    }

    /// Passar de TCP para o UDP ao lado não espera por ganho, mas nunca corta uma imagem a meio.
    fn stays(&self, current: &Option<Arc<Link>>, best: &Option<Arc<Link>>, held: bool) -> bool {
        let (Some(current), Some(best)) = (current, best) else { return false };
        // O gateway passa tudo por uma só fila, noutro continente se for preciso: fica só de reserva.
        let direct = best.medium.kind == "p2p" && current.medium.kind == "gateway" && best.measured().is_some();
        let upgrade = direct || best.udp && !current.udp && best.medium == current.medium && !self.watching;
        if !current.alive() || current.stale() && !best.stale() {
            return false;
        }
        held || !upgrade && !(self.settled() && self.gains(current, best))
    }

    /// Vale a pena trocar só para ganhar tempo? Em uso, só depois de provado: um rádio parado mede dezenas
    /// de vezes mais do que a trabalhar, e as medidas dos dois não se comparam.
    fn gains(&self, current: &Arc<Link>, best: &Arc<Link>) -> bool {
        if same_way(current, best) {
            return false;
        }
        match self.busy() {
            true => self.trials.winner(current).is_some_and(|winner| Arc::ptr_eq(&winner, best)),
            false => clearly_faster(best.tail(), current.tail()),
        }
    }
}

/// A mesma placa daqui e a mesma do outro lado: o que um demora, demora o outro.
pub(super) fn same_way(a: &Link, b: &Link) -> bool {
    a.medium == b.medium && a.remote == b.remote
}

/// Abaixo de um milissegundo também conta: é aí que o cabo ganha ao hotspot.
pub(super) fn clearly_faster(a: Duration, b: Duration) -> bool {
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
