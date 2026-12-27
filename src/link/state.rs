use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::Link;
use super::direct::Progress;
use super::media::{Media, Rules, Session};
use crate::wire::frames::{self, HELD};

/// Depois da última tecla ou movimento, o canal continua reservado este tempo.
const BUSY: Duration = Duration::from_millis(1500);

/// O que o UDP pode demorar a mais do que o TCP ao lado, sem carga, e ainda ser preferido.
const MARGIN: Duration = Duration::from_millis(20);

pub struct State {
    pub links: Vec<Arc<Link>>,
    /// O que se aceita aqui e o que o outro nó disse aceitar.
    pub mine: Rules,
    pub theirs: Rules,
    /// O outro nó já se apresentou.
    pub met: bool,
    pub direct: Option<Progress>,
    control: Option<Arc<Link>>,
    display: Option<Arc<Link>>,
    pub held: BTreeSet<u16>,
    pub last_use: Option<Instant>,
    pub watching: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            links: vec![],
            mine: Rules::ALL,
            theirs: Rules::UNKNOWN,
            met: false,
            direct: None,
            control: None,
            display: None,
            held: BTreeSet::new(),
            last_use: None,
            watching: false,
        }
    }
}

impl State {
    pub fn agreed(&self) -> Rules {
        self.mine.both(self.theirs)
    }

    /// Canais vivos: primeiro os que respondem, do mais rápido para o mais lento.
    pub fn alive(&self) -> Vec<Arc<Link>> {
        let mut alive: Vec<_> = self.links.iter().filter(|link| link.alive()).cloned().collect();
        // Com a internet direta de pé, o gateway só serve de reserva: ela não dá a volta.
        let direct = alive.iter().any(|link| link.medium.kind == "p2p" && !link.stale());
        alive.sort_by_key(|link| (link.stale(), direct && link.medium.kind == "gateway", self.rank(link), !link.udp));
        alive
    }

    /// Tempo de resposta que conta para a escolha: o de UDP passa à frente do TCP ao lado, que mede
    /// o mesmo mas pára com cada pacote perdido.
    fn rank(&self, link: &Arc<Link>) -> Duration {
        let beside = self.links.iter().find(|other| link.udp && !other.udp && other.alive() && other.medium == link.medium);
        match beside {
            // Comparam-se as melhores medidas: uma só perda na primeira não o deixa de fora.
            Some(tcp) if link.measured().is_some() && link.base() <= tcp.base() * 3 / 2 + MARGIN => link.rtt().min(tcp.rtt()),
            _ => link.rtt(),
        }
    }

    /// Este canal pode levar dados de uma sessão com estes meios? Pelo gateway, só depois de o outro
    /// nó dizer que também o aceita.
    fn carries(&self, link: &Link, media: Media) -> bool {
        media.has(link.medium.kind) && (link.medium.kind != "gateway" || self.met)
    }

    /// Na internet direta a sessão vai logo pelas ligações separadas: passar para lá a meio de uma
    /// imagem obrigava a recomeçá-la.
    fn beside_udp(&self, link: &Link) -> bool {
        link.medium.kind == "p2p" && !link.udp && self.links.iter().any(|other| other.udp && other.medium == link.medium && other.alive() && !other.stale())
    }

    /// Um gateway que só apresenta não envia mais nada, peça quem pedir.
    pub fn restrain(&self) {
        let data = self.met && self.agreed().either().has("gateway");
        self.links.iter().filter(|link| link.medium.kind == "gateway").for_each(|link| link.restrain(!data));
    }

    /// Os canais vivos que servem a alguma das sessões.
    pub fn sorted(&self) -> Vec<Arc<Link>> {
        let media = self.agreed().either();
        self.alive().into_iter().filter(|link| self.carries(link, media)).collect()
    }

    /// Mantém o canal do controle, exceto se caiu, se ficou calado havendo outro, ou se
    /// outro ganha com folga e não há nada premido (entre dois canais perdia-se a ordem das teclas).
    fn control(&mut self) -> Option<Arc<Link>> {
        let media = self.agreed().control;
        let best = self.alive().into_iter().find(|link| self.carries(link, media) && !self.beside_udp(link));
        if self.control.as_ref().is_some_and(|current| media.has(current.medium.kind)) && stays(&self.control, &best, !self.held.is_empty(), self.watching) {
            return self.control.clone();
        }
        self.control = best;
        if let Some(link) = &self.control {
            link.send(HELD, frames::codes(self.held.iter().copied()));
        }
        self.control.clone()
    }

    /// Com os mesmos meios, o monitor extra segue o canal do controle.
    pub fn choose(&mut self, session: Session) -> Option<Arc<Link>> {
        let agreed = self.agreed();
        if session == Session::Control || agreed.control == agreed.display {
            return self.control();
        }
        let best = self.alive().into_iter().find(|link| self.carries(link, agreed.display) && !self.beside_udp(link));
        if !(self.display.as_ref().is_some_and(|current| agreed.display.has(current.medium.kind)) && stays(&self.display, &best, false, self.watching)) {
            self.display = best;
        }
        self.display.clone()
    }

    pub fn busy(&self) -> bool {
        self.watching || self.last_use.is_some_and(|at| at.elapsed() < BUSY)
    }
}

/// Passar de TCP para o UDP ao lado não espera por ganho, mas nunca corta uma imagem a meio.
fn stays(current: &Option<Arc<Link>>, best: &Option<Arc<Link>>, held: bool, watching: bool) -> bool {
    let (Some(current), Some(best)) = (current, best) else { return false };
    // O gateway passa tudo por uma só fila, noutro continente se for preciso: fica só de reserva.
    let direct = best.medium.kind == "p2p" && current.medium.kind == "gateway" && best.measured().is_some();
    let upgrade = direct || best.udp && !current.udp && best.medium == current.medium && !watching;
    current.alive() && !(current.stale() && !best.stale()) && (held || !upgrade) && (held || !clearly_faster(best.rtt(), current.rtt()))
}

fn clearly_faster(a: Duration, b: Duration) -> bool {
    a + Duration::from_millis(1) <= b && a * 10 < b * 7
}
