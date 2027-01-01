//! O destino escolhido ao andar de nó em nó, já sem a referência à lista de nós.
use super::targets::Target;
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
}
