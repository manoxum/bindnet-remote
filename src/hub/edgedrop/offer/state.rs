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
    /// O rato voltou à origem com o botão premido: a referência segue o ponteiro onde a coisa está.
    pub(in crate::hub::edgedrop) home: bool,
    pub(in crate::hub::edgedrop) since: Instant,
    /// A miniatura, já pronta a seguir quando a referência estiver do outro lado.
    pub(in crate::hub::edgedrop) preview: Option<Vec<u8>>,
}

impl Offer {
    /// Porque é que a oferta acabou por tempo.
    pub(super) fn expired(&self) -> &'static str {
        match (self.shown, self.released) {
            (true, true) => "largado lá, mas o outro lado nunca pediu os ficheiros; nada foi enviado",
            (true, false) => "não se largaram a tempo; nada foi enviado",
            (false, _) => "o rato não passou para o outro computador em 5 s; nada foi enviado",
        }
    }
}
