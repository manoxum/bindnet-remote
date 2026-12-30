use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::inlet::Inlet;
use super::switch::Switch;
use super::trial::Trials;
use crate::link::{Link, Media, Progress, Rules};
use crate::wire::frames::{BUTTON, KEY, LEAVE, read_code};

/// Depois da última tecla ou movimento, o canal continua reservado este tempo.
const BUSY: Duration = Duration::from_millis(1500);

pub struct State {
    pub links: Vec<Arc<Link>>,
    /// O que se aceita aqui e o que o outro nó disse aceitar.
    pub mine: Rules,
    pub theirs: Rules,
    /// O outro nó já se apresentou.
    pub met: bool,
    pub direct: Option<Progress>,
    pub(super) control: Option<Arc<Link>>,
    pub(super) display: Option<Arc<Link>>,
    pub held: BTreeSet<u16>,
    pub last_use: Option<Instant>,
    pub watching: bool,
    /// Última troca feita só para ganhar tempo.
    pub(super) moved: Option<Instant>,
    pub(super) switch: Switch,
    pub(super) trials: Trials,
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
            trials: Trials::default(),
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
    pub(super) fn carries(&self, link: &Link, media: Media) -> bool {
        media.has(link.medium.kind) && (link.medium.kind != "gateway" || self.met)
    }

    /// Na internet direta vai-se logo pelas ligações separadas: mudar a meio recomeçava a imagem.
    pub(super) fn beside_udp(&self, link: &Link) -> bool {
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

    /// O Bluetooth só fala enquanto não houver outro meio por perto a responder, ou enquanto leva uma sessão.
    pub fn park(&self) {
        let spared = self.links.iter().any(|link| matches!(link.medium.kind, "network" | "usb") && link.alive() && link.measured().is_some() && !link.silent());
        self.links.iter().filter(|link| link.medium.kind == "bluetooth").for_each(|link| {
            let carries = [&self.control, &self.display].into_iter().flatten().any(|current| Arc::ptr_eq(current, link));
            link.park(spared && !carries);
        });
    }

    /// Sem canal a moldura não sai, mas o que se largou deixou de estar premido: senão o HELD do canal
    /// seguinte voltava a carregá-lo e a tecla repetia-se sem parar. Diz sempre que não se enviou.
    pub(super) fn unsent(&mut self, kind: u8, data: &[u8]) -> bool {
        match kind {
            KEY | BUTTON => {
                if let Some((code, false)) = read_code(data) {
                    self.held.remove(&code);
                }
            }
            LEAVE => self.held.clear(),
            _ => {}
        }
        false
    }

    pub fn busy(&self) -> bool {
        self.watching || self.last_use.is_some_and(|at| at.elapsed() < BUSY)
    }
}
