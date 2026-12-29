use std::collections::BTreeMap;

use tokio::sync::mpsc::UnboundedSender;

mod homeward;
mod speed;
mod targets;
mod travel;

use targets::cells;

use super::Peer;
use crate::input::Grab;
use crate::input::edge::borders::Borders;
use crate::input::edge::{Area, Visit};
use crate::input::grid::Cell;
use crate::input::held::Held;
use crate::input::span::Span;
use crate::phone::Gain;
use crate::wire::frames::{LEAVE, Side};

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

/// Leva o rato e o teclado deste computador pelos nós da grelha à volta dele.
pub struct Pilot {
    pub area: Option<Area>,
    /// Monitores daqui e a sua célula; vazio quando contam como um só.
    pub home: Vec<(Cell, Area)>,
    grab: UnboundedSender<Grab>,
    edges: Borders,
    /// Só mudaram as bordas mortas: esperam que o rato volte, porque refazer a captura larga-o.
    late: bool,
    suspended: bool,
    /// O que a captura sabe: com o rato fora, só se lhe diz à volta, para não o largar a meio.
    told: bool,
    held: Held,
    /// Quando se empurrou, a arrastar, a borda do nó que dá para casa.
    shoved: Option<tokio::time::Instant>,
    away: Option<Away>,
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
        Pilot { area: None, home: vec![], grab, edges: Borders::default(), late: false, suspended: false, told: false, held: Held::default(), shoved: None, away: None }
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
                Some(peer) if peer.node.enabled && !peer.unseated.view && peer.reachable().is_some() && !peer.is_my_monitor() => {}
                Some(peer) => self.come_home(peer, None),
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
    }

    /// Diz à captura as bordas que ainda não sabe.
    fn announce(&mut self) {
        if std::mem::take(&mut self.late) {
            eprintln!("bordas que levam o rato: {:?}; sem saída noutro ecrã: {}", self.edges.sides, self.edges.dead.len());
            let _ = self.grab.send(Grab::Edges(self.edges.clone()));
        }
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

    /// O nó entrou aqui: se o rato daqui estava nele, volta. Um não fica preso no outro.
    pub fn yield_to(&mut self, peer: &mut Peer) {
        if self.away.as_ref().is_some_and(|away| away.node == peer.node.id) {
            // Sem repor a posição: a entrada dele é que diz onde o ponteiro fica.
            peer.drive(LEAVE, vec![]);
            self.away = None;
            self.release(None);
        }
    }

    /// O nó deixou de estar disponível: o rato volta a este computador.
    pub fn forget(&mut self, node: &str) {
        if self.away.as_ref().is_some_and(|away| away.node == node)
            && let Some(away) = self.away.take()
        {
            self.release(Some(away.from));
        }
    }

    /// Volta já a este computador, para onde se tinha saído.
    pub fn abort(&mut self, peers: &mut BTreeMap<String, Peer>) {
        if let Some(peer) = self.target().and_then(|node| peers.get_mut(&node)) {
            self.come_home(peer, None);
        }
    }

    fn release(&mut self, at: Option<(f64, f64)>) {
        self.held.release();
        let _ = self.grab.send(Grab::Release(at));
        self.tell_suspended();
        self.announce();
    }
}
