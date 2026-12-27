use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::choice::stays;
use super::inlet::Inlet;
use super::switch::Switch;
use crate::link::{Link, Media, Progress, Rules, Session};

/// Depois da última tecla ou movimento, o canal continua reservado este tempo.
const BUSY: Duration = Duration::from_millis(1500);

/// Depois de trocar por um canal mais rápido, fica-se nele pelo menos isto; se se calar, perde a vez.
const DWELL: Duration = Duration::from_secs(5);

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
    /// Última troca feita só para ganhar tempo.
    moved: Option<Instant>,
    switch: Switch,
    pub inlet: Inlet,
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
            moved: None,
            switch: Switch::default(),
            inlet: Inlet::default(),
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

    /// Este canal pode levar dados de uma sessão com estes meios? Pelo gateway, só depois de o outro
    /// nó dizer que também o aceita.
    fn carries(&self, link: &Link, media: Media) -> bool {
        media.has(link.medium.kind) && (link.medium.kind != "gateway" || self.met)
    }

    /// Na internet direta vai-se logo pelas ligações separadas: mudar a meio recomeçava a imagem.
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
        if self.control.as_ref().is_some_and(|current| current.silent()) {
            self.park();
        }
        let best = self.alive().into_iter().find(|link| self.carries(link, media) && !self.beside_udp(link));
        if self.control.as_ref().is_some_and(|current| media.has(current.medium.kind))
            && stays(&self.control, &best, !self.held.is_empty(), self.watching, self.settled())
        {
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
        let best = self.alive().into_iter().find(|link| self.carries(link, agreed.display) && !self.beside_udp(link));
        if !(self.display.as_ref().is_some_and(|current| agreed.display.has(current.medium.kind))
            && stays(&self.display, &best, false, self.watching, self.settled()))
        {
            self.display = best;
        }
        self.display.clone()
    }

    fn settled(&self) -> bool {
        self.moved.is_none_or(|at| at.elapsed() > DWELL)
    }

    /// O Bluetooth só fala enquanto não houver outro meio por perto a responder, ou enquanto leva uma sessão.
    pub fn park(&self) {
        let spared = self.links.iter().any(|link| matches!(link.medium.kind, "network" | "usb") && link.alive() && link.measured().is_some() && !link.silent());
        self.links.iter().filter(|link| link.medium.kind == "bluetooth").for_each(|link| {
            let carries = [&self.control, &self.display].into_iter().flatten().any(|current| Arc::ptr_eq(current, link));
            link.park(spared && !carries);
        });
    }

    pub fn busy(&self) -> bool {
        self.watching || self.last_use.is_some_and(|at| at.elapsed() < BUSY)
    }
}
