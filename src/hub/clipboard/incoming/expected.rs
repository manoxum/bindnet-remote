//! Os lotes que se pediram ao largar a referência: cada um vale uma vez, e um novo não tira a vez ao anterior.
use std::time::Duration;

use tokio::time::Instant;

use super::Inbound;

/// Quanto vale o pedido.
const WORTH: Duration = Duration::from_secs(30);

/// O número, quando, e se exige que o nó ainda mande aqui.
#[derive(Default)]
pub(super) struct Expected(Vec<(u32, Instant, bool)>);

impl Expected {
    /// Este lote foi pedido? `drives`: o nó manda aqui.
    pub fn take(&mut self, batch: u32, drives: bool) -> bool {
        let wanted = |(id, at, drive): &(u32, Instant, bool)| *id == batch && at.elapsed() < WORTH && (drives || !*drive);
        let found = self.0.iter().position(wanted);
        found.map(|at| self.0.swap_remove(at)).is_some()
    }
}

impl Inbound {
    pub fn expect(&self, batch: u32, needs_drive: bool) {
        let Expected(expected) = &mut self.inner.lock().unwrap().expected;
        expected.retain(|(_, at, _)| at.elapsed() < WORTH);
        expected.push((batch, Instant::now(), needs_drive));
    }

    /// Os outros esperam enquanto este nó ainda manda um.
    pub fn renew(&self) {
        let Expected(expected) = &mut self.inner.lock().unwrap().expected;
        // Um vencido não volta a valer.
        expected.retain(|(_, at, _)| at.elapsed() < WORTH);
        expected.iter_mut().for_each(|expected| expected.1 = Instant::now());
    }
}
