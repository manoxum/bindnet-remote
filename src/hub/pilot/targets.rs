//! O que há em cada célula: um nó inteiro, um dos seus monitores ou um daqui.
use std::collections::BTreeMap;

use super::{Pilot, SIDES};
use crate::hub::Peer;
use crate::input::edge::Area;
use crate::input::edge::borders::Borders;
use crate::input::grid::{self, Cell, HOME};
use crate::input::span::Span;
use crate::wire::frames::Side;

pub struct Target<'a> {
    pub peer: &'a Peer,
    /// Qual dos monitores que anunciou; sem ele é o conjunto.
    pub screen: Option<u8>,
    pub size: (f64, f64),
    /// As células que o ladrilho dele ocupa.
    pub span: Span,
}

/// Nós da grelha a que o rato pode ir agora; um desligado salta-se.
pub fn cells(peers: &BTreeMap<String, Peer>) -> BTreeMap<Cell, Target<'_>> {
    let usable = |peer: &&Peer| peer.node.enabled && peer.node.is_mine_to_control() && !peer.is_my_monitor();
    let mut found = BTreeMap::new();
    // Dois na mesma célula: fica o primeiro pela ordem dos identificadores.
    for peer in peers.values().filter(usable) {
        let Some(size) = peer.reachable() else { continue };
        let node = &peer.node;
        let screens = peer.greeting.as_ref().map(|greeting| greeting.screens.as_slice()).unwrap_or_default();
        let mut split = false;
        for (index, monitor) in screens.iter().enumerate().take(u8::MAX.into()) {
            let Some(spot) = node.screens.get(&monitor.name) else { continue };
            let size = (monitor.width.into(), monitor.height.into());
            let span = Span::new((spot.x, spot.y), 1, 1);
            found.entry((spot.x, spot.y)).or_insert(Target { peer, screen: Some(index as u8), size, span });
            split = true;
        }
        if !split && let Some(cell) = grid::cell(node.x, node.y, &node.side, node.position) {
            let span = Span::new(cell, node.w, node.h);
            for cell in span.cells().filter(|cell| *cell != HOME) {
                found.entry(cell).or_insert(Target { peer, screen: None, size, span });
            }
        }
    }
    found
}

impl Pilot {
    /// Os monitores daqui; juntos, são um só na célula do meio.
    pub(super) fn screens(&self) -> Vec<(Cell, Area)> {
        let whole = self.area.unwrap_or(Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 });
        if self.home.is_empty() { vec![(HOME, whole)] } else { self.home.clone() }
    }

    /// Que nó está ao lado de cada borda daqui, pela grelha. Um monitor a projetar outro nó
    /// (`self.projected`) tem esse nó como vizinho em qualquer lado, mesmo que a grelha de KVM
    /// normal diga outra coisa (ou nada) para esse monitor: quem olha para o monitor está a ver
    /// esse nó, é para lá que faz sentido ir.
    pub(in crate::hub) fn neighbours(&self, peers: &BTreeMap<String, Peer>) -> Vec<(Side, String)> {
        if self.covered {
            return vec![];
        }
        let found = cells(peers);
        let nodes: Vec<Cell> = found.keys().copied().collect();
        let screens: Vec<Cell> = self.screens().into_iter().map(|(cell, _)| cell).collect();
        let pairs = SIDES.into_iter().flat_map(|side| screens.iter().map(move |from| (side, *from)));
        pairs
            .filter_map(|(side, from)| match self.projected.get(&from) {
                Some(node) => Some((side, node.clone())),
                None => Some((side, found[&grid::step(&nodes, &screens, from, side, 0.5)?.0].peer.node.id.clone())),
            })
            .collect()
    }

    /// Por que bordas dos monitores daqui se chega a algum nó. Um monitor a projetar fica sempre
    /// aberto, em qualquer lado (ver `neighbours`).
    pub(super) fn borders(&self, peers: &BTreeMap<String, Peer>) -> Borders {
        let found: Vec<Cell> = cells(peers).into_keys().collect();
        let screens = self.screens();
        let taken: Vec<Cell> = screens.iter().map(|(cell, _)| *cell).collect();
        let mut borders = Borders::default();
        for side in SIDES.into_iter().filter(|_| !self.covered) {
            let (open, dead): (Vec<_>, Vec<_>) =
                screens.iter().partition(|(cell, _)| self.projected.contains_key(cell) || grid::leads(&found, &taken, *cell, side));
            if !open.is_empty() {
                borders.sides.push(side);
                borders.dead.extend(dead.into_iter().map(|(_, area)| (area, side)));
            }
        }
        borders
    }
}
