//! O destino escolhido ao andar de nó em nó, já sem a referência à lista de nós.
use std::collections::BTreeMap;

use super::targets::Target;
use crate::hub::Peer;
use crate::input::grid::Cell;
use crate::input::span::Span;

pub(super) struct Place {
    pub(super) node: String,
    pub(super) screen: Option<u8>,
    pub(super) size: (f64, f64),
    pub(super) span: Span,
}

impl Place {
    pub(super) fn of(target: &Target) -> Place {
        Place { node: target.peer.node.id.clone(), screen: target.screen, size: target.size, span: target.span }
    }

    /// O monitor `from` está a projetar `node` (`Pilot::projected`): o nó ocupa-o inteiro, como
    /// um ladrilho de uma só célula.
    pub(super) fn projected(node: String, from: Cell, peers: &BTreeMap<String, Peer>) -> Option<Place> {
        let size = peers.get(&node)?.reachable()?;
        Some(Place { node, screen: None, size, span: Span::new(from, 1, 1) })
    }
}
