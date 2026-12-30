//! O que daqui se oferece ao outro lado, por referência.
use tokio::time::Instant;

use super::window::Load;

pub(in crate::hub::edgedrop) struct Offer {
    pub(in crate::hub::edgedrop) node: String,
    pub(in crate::hub::edgedrop) batch: u32,
    pub(in crate::hub::edgedrop) load: Load,
    /// O que se lê na referência; lê-se o disco uma só vez, ao apanhar.
    pub(in crate::hub::edgedrop) label: String,
    /// A referência já está do outro lado; e se foi este rato que a levou.
    pub(in crate::hub::edgedrop) shown: bool,
    pub(in crate::hub::edgedrop) carried: bool,
    /// Largada: espera-se o pedido do envio.
    pub(in crate::hub::edgedrop) released: bool,
    pub(in crate::hub::edgedrop) since: Instant,
    /// A miniatura, já pronta a seguir quando a referência estiver do outro lado.
    pub(in crate::hub::edgedrop) preview: Option<Vec<u8>>,
}
