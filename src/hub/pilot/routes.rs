//! Por onde se sai dos monitores daqui, pela grelha: as bordas abertas, quem está ao lado de cada uma
//! e a passagem para outro monitor daqui que o sistema não tem encostado. Um monitor a projetar um
//! nó é um ecrã como os outros, na sua célula: entra-se nele por onde a grelha o mostra.
use std::collections::BTreeMap;

use super::{Pilot, SIDES};
use crate::hub::Peer;
use crate::input::edge::Area;
use crate::input::edge::borders::Borders;
use crate::input::grid::{self, Cell};
use crate::input::span::Span;
use crate::wire::frames::Side;

/// Um vizinho: de que lado de que monitor daqui está.
#[derive(Clone, Debug, PartialEq)]
pub struct Beside {
    pub side: Side,
    pub on: Area,
    pub node: String,
}

/// O que está do outro lado de uma borda do nó onde o rato anda.
#[derive(Debug, PartialEq)]
pub enum Way {
    /// Um monitor daqui, e o nó que lá se mostra, se for o caso.
    Home(Option<String>),
    Node(String),
}

impl Pilot {
    /// Por onde se sai do nó onde o rato anda, a direito, e em que monitor dele se está. As mesmas
    /// contas do andar do rato.
    pub(in crate::hub) fn ways(&self, peers: &BTreeMap<String, Peer>) -> (Option<u8>, Vec<(Side, Way)>) {
        let Some(away) = &self.away else { return (None, vec![]) };
        (away.screen, self.around(peers, away.span))
    }

    /// O mesmo à volta do monitor daqui que mostra `node`.
    pub(in crate::hub) fn around_shown(&self, peers: &BTreeMap<String, Peer>, node: &str) -> Vec<(Side, Way)> {
        let cell = self.projected.iter().find(|(_, shown)| *shown == node).map(|(cell, _)| *cell);
        cell.map(|cell| self.around(peers, Span::new(cell, 1, 1))).unwrap_or_default()
    }

    fn around(&self, peers: &BTreeMap<String, Peer>, span: Span) -> Vec<(Side, Way)> {
        let (found, screens) = (self.targets(peers), self.screens());
        let all: Vec<Cell> = found.keys().copied().chain(screens.iter().map(|screen| screen.0)).filter(|cell| !span.cells().any(|own| own == *cell)).collect();
        let way = |side: Side| {
            let (from, at) = span.leave(side, 0.5);
            let (there, _) = grid::step(&all, &[], from, side, at)?;
            if screens.iter().any(|screen| screen.0 == there) {
                return Some(Way::Home(self.projected.get(&there).cloned()));
            }
            found.get(&there).filter(|target| !target.peer.is_walled()).map(|target| Way::Node(target.peer.node.id.clone()))
        };
        SIDES.into_iter().filter_map(|side| Some((side, way(side)?))).collect()
    }

    /// O monitor daqui que se segue na grelha, sem nenhum nó pelo meio, se o sistema não os tiver
    /// encostados: só saltando é que se lá chega. Sem ecrãs arrumados à mão manda o sistema.
    fn leap(&self, nodes: &[Cell], from: Cell, side: Side) -> Option<Area> {
        self.beyond(nodes, from, side).filter(|(touching, _)| !touching).map(|(_, there)| there)
    }

    /// O mesmo, encostado (`true`) ou não: no Windows e no macOS também uma passagem entre monitores
    /// encostados se capta, e quem a captou tem de a acabar.
    pub(super) fn beyond(&self, nodes: &[Cell], from: Cell, side: Side) -> Option<(bool, Area)> {
        let screens = self.screens();
        let all = nodes.iter().copied().chain(screens.iter().map(|(cell, _)| *cell));
        let next = grid::next(all, from, side)?;
        let here = screens.iter().find(|(cell, _)| *cell == from)?.1;
        screens.iter().find(|(cell, _)| *cell == next).map(|(_, area)| (here.touches(area, side), *area)).filter(|(touching, _)| *touching || self.arranged)
    }

    /// O ponteiro está aqui: é deste monitor que se fala. A mesma borda de dois pode dar para nós diferentes.
    pub(in crate::hub) fn pointed(&mut self, (x, y): (f64, f64)) {
        if let Some((cell, _)) = self.screens().into_iter().find(|(_, area)| area.holds(x, y)) {
            self.edge = Some(cell);
        }
    }

    /// Que nó está ao lado de cada borda de cada monitor daqui.
    pub(in crate::hub) fn beside(&self, peers: &BTreeMap<String, Peer>) -> Vec<Beside> {
        if self.covered {
            return vec![];
        }
        let found = self.targets(peers);
        let nodes: Vec<Cell> = found.keys().copied().collect();
        let mut screens = self.screens();
        // O monitor onde o rato empurrou por último vem primeiro: a mesma borda de dois monitores
        // pode dar para nós diferentes.
        screens.sort_by_key(|(cell, _)| Some(*cell) != self.edge);
        let taken: Vec<Cell> = screens.iter().map(|(cell, _)| *cell).collect();
        let pairs = SIDES.into_iter().flat_map(|side| screens.iter().map(move |(from, on)| (side, *from, *on)));
        pairs
            .filter_map(|(side, from, on)| {
                let (cell, _) = grid::step(&nodes, &taken, from, side, 0.5)?;
                Some(Beside { side, on, node: found[&cell].peer.node.id.clone() })
            })
            .collect()
    }

    pub(in crate::hub) fn neighbours(&self, peers: &BTreeMap<String, Peer>) -> Vec<(Side, String)> {
        self.beside(peers).into_iter().map(|beside| (beside.side, beside.node)).collect()
    }

    /// Por que bordas dos monitores daqui se chega a algum lado.
    pub(super) fn borders(&self, peers: &BTreeMap<String, Peer>) -> Borders {
        let found: Vec<Cell> = self.targets(peers).into_keys().collect();
        let screens = self.screens();
        let taken: Vec<Cell> = screens.iter().map(|(cell, _)| *cell).collect();
        let mut borders = Borders::default();
        for side in SIDES.into_iter().filter(|_| !self.covered) {
            let straight = |cell: Cell| grid::step(&found, &taken, cell, side, 0.5).is_some() || self.leap(&found, cell, side).is_some();
            let (open, dead): (Vec<_>, Vec<_>) = screens.iter().partition(|(cell, _)| straight(*cell) || grid::leads(&found, &taken, *cell, side));
            if open.is_empty() {
                continue;
            }
            borders.sides.push(side);
            borders.dead.extend(dead.into_iter().map(|(_, area)| (area, side)));
            // Outro monitor encostado aqui, mas que na grelha não é o que se segue.
            let touched = |area: &Area| screens.iter().any(|(_, other)| area.touches(other, side));
            borders.through.extend(open.into_iter().filter(|(cell, area)| straight(*cell) && touched(area)).map(|(_, area)| (area, side)));
        }
        borders
    }
}
