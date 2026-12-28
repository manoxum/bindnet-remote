//! Uma prova: medidas seguidas, para comparar dois canais nas mesmas condições. As primeiras só acordam o rádio.
use std::time::Duration;

use tokio::time::Instant;

use super::Health;

pub const STEP: Duration = Duration::from_millis(20);
/// Ao fim disto acaba, tenham ou não voltado as respostas.
const LASTS: Duration = Duration::from_millis(700);
const WAKING: usize = 5;
const COUNTED: usize = 20;

#[derive(Default)]
pub struct Trial {
    until: Option<Instant>,
    seen: usize,
    samples: Vec<Duration>,
}

impl Health {
    pub fn try_out(&self) {
        *self.trial.lock().unwrap() = Trial { until: Some(Instant::now() + LASTS), ..Trial::default() };
    }

    pub fn trying(&self) -> bool {
        self.trial.lock().unwrap().until.is_some_and(|until| Instant::now() < until)
    }

    /// Junta uma medida à prova a decorrer; `false` se não há nenhuma.
    pub(super) fn tried(&self, sample: Duration) -> bool {
        let mut trial = self.trial.lock().unwrap();
        if trial.until.is_none_or(|until| Instant::now() >= until) {
            return false;
        }
        trial.seen += 1;
        if trial.seen > WAKING {
            trial.samples.push(sample);
        }
        if trial.samples.len() == COUNTED {
            trial.until = None;
        }
        true
    }

    /// O que a última prova deu.
    pub fn outcome(&self) -> Vec<Duration> {
        self.trial.lock().unwrap().samples.clone()
    }
}
