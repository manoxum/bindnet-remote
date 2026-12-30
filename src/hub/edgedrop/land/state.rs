//! A referência à vista e o que se pediu ao largar.
use tokio::time::Instant;

use crate::dropzone::Spot;
use crate::hub::edgedrop::Carry;

pub(in crate::hub::edgedrop) struct Ghost {
    pub(in crate::hub::edgedrop) node: String,
    pub(in crate::hub::edgedrop) batch: u32,
    /// O botão é o daqui (o arrasto veio do computador que este controla).
    pub(in crate::hub::edgedrop) local: bool,
    pub(in crate::hub::edgedrop) since: Instant,
    /// É o esqueleto de uma janela: ao largar não há ficheiros, há uma janela por vir.
    pub(in crate::hub::edgedrop) window: bool,
}

#[derive(Default)]
pub(in crate::hub::edgedrop) struct Land {
    pub(in crate::hub::edgedrop) ghost: Option<Ghost>,
    /// Pedido já feito: o lote e a pasta.
    pub(in crate::hub::edgedrop) waiting: Option<(String, u32, Spot, Instant)>,
    /// A miniatura que chegou (pode vir antes da referência).
    pub(in crate::hub::edgedrop) preview: Option<(String, u32, crate::preview::Preview)>,
}

impl Carry {
    /// O lote que se pediu ao largar, e para que pasta vai.
    pub(in crate::hub) fn expects(&mut self, node: &str, batch: u32) -> Option<Spot> {
        self.land.waiting.take_if(|waiting| waiting.0 == node && waiting.1 == batch).map(|waiting| waiting.2)
    }
}
