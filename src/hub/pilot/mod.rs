use std::collections::BTreeMap;

use tokio::sync::mpsc::UnboundedSender;

mod homeward;
mod notes;
mod place;
mod routes;
mod speed;
mod targets;
mod travel;

pub(in crate::hub) use routes::Way;

use super::Peer;
use crate::input::Grab;
use crate::input::edge::borders::Borders;
use crate::input::edge::{Area, Visit};
use crate::input::grid::Cell;
use crate::input::held::Held;
use crate::input::span::Span;
use crate::phone::Gain;
use crate::wire::frames::Side;

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

/// Leva o rato e o teclado deste computador pelos nós da grelha à volta dele.
pub struct Pilot {
    pub area: Option<Area>,
    /// Monitores daqui e a sua célula; vazio quando contam como um só.
    pub home: Vec<(Cell, Area)>,
    /// Os monitores daqui foram arrumados à mão na grelha: é ela que diz por onde se passa.
    pub arranged: bool,
    /// Monitores daqui que agora mostram outro nó (`hub/screens/project.rs`): a célula de cada um
    /// e o nó que lá se vê, que está aí e não na célula que tinha.
    pub projected: BTreeMap<Cell, String>,
    /// O único ecrã daqui está a projetar: nenhuma borda leva a lado nenhum.
    pub covered: bool,
    grab: UnboundedSender<Grab>,
    /// O monitor donde se empurrou uma borda pela última vez.
    edge: Option<Cell>,
    edges: Borders,
    /// Só mudaram as bordas mortas: esperam que o rato volte, porque refazer a captura larga-o.
    late: bool,
    suspended: bool,
    /// O que a captura sabe: com o rato fora, só se lhe diz à volta, para não o largar a meio.
    told: bool,
    held: Held,
    /// O botão premido veio de casa (arrasto retomado no nó).
    adopted: bool,
    /// Quando se empurrou, a arrastar, a borda do nó que dá para casa.
    shoved: Option<tokio::time::Instant>,
    /// Quanto se andou a arrastar na direção da porta, e quando foi a última vez.
    leaned: (f64, Option<tokio::time::Instant>),
    away: Option<Away>,
    /// A última razão registada para o rato não passar.
    why: String,
}

/// O cursor está noutro nó.
struct Away {
    node: String,
    /// As células do ladrilho onde se está.
    span: Span,
    screen: Option<u8>,
    visit: Visit,
    gain: Option<Gain>,
    /// Por onde se saiu, para voltar se a ligação cair.
    from: (f64, f64),
}

impl Pilot {
    pub fn new(grab: UnboundedSender<Grab>) -> Pilot {
        Pilot {
            area: None,
            home: vec![],
            arranged: false,
            projected: BTreeMap::new(),
            covered: false,
            grab,
            edge: None,
            edges: Borders::default(),
            late: false,
            suspended: false,
            told: false,
            held: Held::default(),
            adopted: false,
            shoved: None,
            leaned: (0.0, None),
            away: None,
            why: String::new(),
        }
    }

    pub fn driving(&self) -> bool {
        self.away.is_some()
    }

    pub fn target(&self) -> Option<String> {
        self.away.as_ref().map(|away| away.node.clone())
    }

    pub fn arrange(&mut self, peers: &mut BTreeMap<String, Peer>, may_grab: bool) {
        if let Some(node) = self.target() {
            match peers.get_mut(&node) {
                Some(peer) if !self.covered && peer.node.enabled && !peer.unseated.view && peer.reachable().is_some() && !peer.is_my_monitor() => {}
                Some(peer) => {
                    let why = peer.unusable().unwrap_or("o nó deixou de estar disponível");
                    self.come_home(peer, None, why);
                }
                None => self.forget(&node),
            }
        }
        let edges = if may_grab { self.borders(peers) } else { Borders::default() };
        if edges != self.edges {
            let later = self.driving() && edges.sides == self.edges.sides;
            self.edges = edges;
            self.late = true;
            if !later {
                self.announce();
            }
        }
        self.note_reasons(peers, may_grab);
    }

    /// Diz à captura as bordas que ainda não sabe.
    fn announce(&mut self) {
        if std::mem::take(&mut self.late) {
            eprintln!("bordas que levam o rato: {:?}; sem saída noutro ecrã: {}", self.edges.sides, self.edges.dead.len());
            let _ = self.grab.send(Grab::Edges(self.edges.clone()));
        }
    }

    /// «Retomar» uma captura que o sistema parou.
    pub fn grab_again(&self) {
        let _ = self.grab.send(Grab::Again);
    }

    pub fn suspend(&mut self, on: bool) {
        self.suspended = on;
        self.tell_suspended();
    }

    fn tell_suspended(&mut self) {
        if self.away.is_none() && self.told != self.suspended {
            self.told = self.suspended;
            let _ = self.grab.send(Grab::Suspend(self.told));
        }
    }
}
