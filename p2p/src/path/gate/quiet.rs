//! O silêncio do outro lado enquanto se lhe envia: numa ligação viva há sempre confirmações.
use std::time::Duration;

use tokio::time::Instant;

use super::DOUBT;

#[derive(Default)]
pub struct Quiet {
    /// O primeiro envio depois da última coisa que chegou.
    since: Option<Instant>,
    told: bool,
}

impl Quiet {
    /// Saiu um pacote. `true`, uma vez por silêncio, quando já é de estranhar; `round` é a volta
    /// que o caminho costuma levar.
    pub fn sent(&mut self, round: Option<Duration>) -> bool {
        self.since.get_or_insert_with(Instant::now);
        self.lasts(round) && !std::mem::replace(&mut self.told, true)
    }

    pub fn heard(&mut self) {
        *self = Quiet::default();
    }

    pub fn lasts(&self, round: Option<Duration>) -> bool {
        self.since.is_some_and(|at| at.elapsed() >= patience(round))
    }
}

/// Quanto se espera por uma resposta: um caminho demorado não está calado.
pub fn patience(round: Option<Duration>) -> Duration {
    DOUBT.max(round.unwrap_or_default() * 2)
}
