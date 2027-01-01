//! O que há em cada célula: um nó inteiro, um dos seus monitores ou um daqui.
use std::collections::{BTreeMap, BTreeSet};

use super::Pilot;
use crate::hub::Peer;
use crate::input::edge::Area;
use crate::input::grid::{self, Cell, HOME};
use crate::input::span::Span;

pub struct Target<'a> {
    pub peer: &'a Peer,
    /// Qual dos monitores que anunciou; sem ele é o conjunto.
    pub screen: Option<u8>,
    pub size: (f64, f64),
    /// As células que o ladrilho dele ocupa.
    pub span: Span,
}

/// Um ladrilho em cima de outro anda para fora até haver lugar, e só ocupa várias células se
/// couberem: a mesma regra da grelha que se vê, senão o rato seguia outra ordem.
fn settle(mut span: Span, taken: &mut BTreeSet<Cell>) -> Span {
    while taken.contains(&span.origin) {
        let (x, y) = span.origin;
        span.origin = if x.abs() >= y.abs() && x != 0 { (x + x.signum(), y) } else { (x, if y < 0 { y - 1 } else { y + 1 }) };
    }
    if span.cells().any(|cell| taken.contains(&cell)) {
        span.size = (1, 1);
    }
    taken.extend(span.cells());
    span
}

/// Nós da grelha a que o rato pode ir agora; um desligado salta-se, mas guarda o seu lugar.
/// `screens` são as células dos monitores daqui. Os nós em `shown` já se veem num desses monitores,
/// e é lá que estão: a célula que tinham antes não conta. Diz também as células de todos os que
/// este computador tem em uso, mesmo sem ligação agora.
fn cells<'a>(peers: &'a BTreeMap<String, Peer>, screens: &[Cell], shown: &BTreeMap<Cell, String>) -> (BTreeMap<Cell, Target<'a>>, Vec<Cell>) {
    let mut taken: BTreeSet<Cell> = screens.iter().copied().chain([HOME]).collect();
    let (mut found, mut seats) = (BTreeMap::new(), vec![]);
    let placed = |peer: &&Peer| peer.node.is_mine_to_control() && !peer.is_my_monitor() && !shown.values().any(|node| *node == peer.node.id);
    for peer in peers.values().filter(placed) {
        let (node, size) = (&peer.node, peer.reachable().filter(|_| peer.node.enabled));
        let monitors = peer.greeting.as_ref().map(|greeting| greeting.screens.as_slice()).unwrap_or_default();
        let mut put = |span: Span, screen: Option<u8>, size: Option<(f64, f64)>| {
            let span = settle(span, &mut taken);
            seats.extend(span.cells().filter(|_| node.enabled));
            let Some(size) = size else { return };
            found.extend(span.cells().map(|cell| (cell, Target { peer, screen, size, span })));
        };
        let mut split = false;
        for (index, monitor) in monitors.iter().enumerate().take(u8::MAX.into()) {
            let Some(spot) = node.screens.get(&monitor.name) else { continue };
            put(Span::new((spot.x, spot.y), 1, 1), Some(index as u8), size.map(|_| (monitor.width.into(), monitor.height.into())));
            split = true;
        }
        if !split && let Some(cell) = grid::cell(node.x, node.y, &node.side, node.position) {
            put(Span::new(cell, node.w, node.h), None, size);
        }
    }
    (found, seats)
}

impl Pilot {
    /// Os nós a que se pode ir, pela grelha que este computador tem.
    pub(super) fn targets<'a>(&self, peers: &'a BTreeMap<String, Peer>) -> BTreeMap<Cell, Target<'a>> {
        self.cells(peers).0
    }

    /// As células dos nós em uso, ligados ou não: é o que há entre os monitores daqui.
    pub(in crate::hub) fn seats(&self, peers: &BTreeMap<String, Peer>) -> Vec<Cell> {
        self.cells(peers).1
    }

    fn cells<'a>(&self, peers: &'a BTreeMap<String, Peer>) -> (BTreeMap<Cell, Target<'a>>, Vec<Cell>) {
        let screens: Vec<Cell> = self.screens().into_iter().map(|(cell, _)| cell).collect();
        cells(peers, &screens, &self.projected)
    }

    /// Os monitores daqui; juntos, são um só na célula do meio.
    pub(super) fn screens(&self) -> Vec<(Cell, Area)> {
        let whole = self.area.unwrap_or(Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 });
        if self.home.is_empty() { vec![(HOME, whole)] } else { self.home.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_over_another_moves_outwards_like_in_the_grid() {
        let mut taken = BTreeSet::from([HOME, (1, 0)]);
        assert_eq!(settle(Span::new((1, 0), 1, 1), &mut taken).origin, (2, 0));
        assert_eq!(settle(Span::new((-1, 0), 1, 1), &mut taken).origin, (-1, 0));
        assert_eq!(settle(Span::new((0, 1), 2, 1), &mut taken), Span::new((0, 1), 2, 1));
        // Não cabe ao largo: fica numa só célula.
        assert_eq!(settle(Span::new((-1, 1), 2, 1), &mut taken), Span::new((-1, 1), 1, 1));
    }
}
