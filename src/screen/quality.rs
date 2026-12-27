use std::time::Duration;

use tokio::time::Instant;

/// Débitos em kbit/s, do melhor para o que passa em redes fracas. Texto a deslizar em
/// 1080p só fica legível perto dos 20 000.
const RATES: [u32; 5] = [20000, 10000, 5000, 2500, 1000];
/// Duas falhas neste intervalo: a rede não aguenta esta qualidade.
const STRUGGLING: Duration = Duration::from_secs(6);
/// Com a rede estável este tempo, experimenta-se a qualidade acima; dobra se não resultar.
const STEADY: Duration = Duration::from_secs(30);
const MAX_STEADY: Duration = Duration::from_secs(480);

/// O que se pede ao codificador, conforme a rede aguenta.
pub struct Quality {
    pub step: usize,
    pub steady: Duration,
    narrow: bool,
    failed: Option<Instant>,
    climbed: Option<Instant>,
}

impl Default for Quality {
    fn default() -> Self {
        Quality { step: 0, steady: STEADY, narrow: false, failed: None, climbed: None }
    }
}

impl Quality {
    pub fn rate(&self) -> u32 {
        RATES[self.step]
    }

    /// Mudou de meio: por Bluetooth começa pelo que lá cabe; de volta a outro, pelo melhor.
    pub fn travel(&mut self, narrow: bool) {
        if narrow != self.narrow {
            *self = Quality { narrow, step: if narrow { RATES.len() - 1 } else { 0 }, ..Quality::default() };
        }
    }

    pub fn climb(&mut self) {
        self.step -= 1;
        self.climbed = Some(Instant::now());
    }

    pub fn fail(&mut self) {
        let recent = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < STRUGGLING);
        if recent(self.climbed) {
            self.steady = (self.steady * 2).min(MAX_STEADY);
        }
        if recent(self.failed) || recent(self.climbed) {
            self.step = (self.step + 1).min(RATES.len() - 1);
        }
        self.failed = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::sleep;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn quality_drops_and_recovers() {
        let mut quality = Quality::default();
        quality.fail();
        assert_eq!(quality.step, 0, "uma falha isolada não baixa a qualidade");
        sleep(Duration::from_secs(1)).await;
        quality.fail();
        assert_eq!(quality.step, 1);
        sleep(STEADY).await;
        quality.climb();
        assert_eq!(quality.step, 0);
        // Não aguentou: volta abaixo logo e espera mais antes de voltar a tentar.
        quality.fail();
        assert_eq!((quality.step, quality.steady), (1, STEADY * 2));
        quality.travel(true);
        assert_eq!(quality.rate(), 1000, "o Bluetooth não leva mais");
        quality.travel(false);
        assert_eq!((quality.step, quality.steady), (0, STEADY));
    }
}
