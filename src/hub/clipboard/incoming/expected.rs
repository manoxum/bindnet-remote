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

    fn add(&mut self, batch: u32, needs_drive: bool) {
        self.prune();
        self.0.push((batch, Instant::now(), needs_drive));
    }

    fn renew(&mut self) {
        // Um vencido não volta a valer.
        self.prune();
        self.0.iter_mut().for_each(|expected| expected.1 = Instant::now());
    }

    fn prune(&mut self) {
        self.0.retain(|(_, at, _)| at.elapsed() < WORTH);
    }
}

impl Inbound {
    pub fn expect(&self, batch: u32, needs_drive: bool) {
        self.inner.lock().unwrap().expected.add(batch, needs_drive);
    }

    /// Os outros esperam enquanto este nó ainda manda um.
    pub fn renew(&self) {
        self.inner.lock().unwrap().expected.renew();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn what_expired_is_not_brought_back_by_renewing() {
        let mut expected = Expected::default();
        expected.add(1, false);
        tokio::time::advance(WORTH / 2).await;
        expected.0.push((2, Instant::now(), false));
        tokio::time::advance(WORTH / 2).await;
        expected.renew();
        assert!(!expected.take(1, false), "já tinha vencido");
        tokio::time::advance(WORTH * 3 / 4).await;
        assert!(expected.take(2, false), "este ainda valia, e renovou-se");
        assert!(!expected.take(2, false), "cada um vale uma vez");
    }
}
