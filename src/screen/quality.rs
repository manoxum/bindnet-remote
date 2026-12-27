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
/// Começou-se baixo só por prudência: se couber, sobe-se cedo.
const PROBE: Duration = Duration::from_secs(5);
/// Um telefone com o Wi-Fi bom responde em menos do que isto.
const DISTANT: Duration = Duration::from_millis(25);
const FAR: Duration = Duration::from_millis(100);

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

    /// O maior débito que cabe, com folga para o som, o controle e as imagens completas.
    pub fn fitting(kbps: u32) -> u32 {
        RATES.into_iter().find(|rate| rate * 5 / 4 <= kbps).unwrap_or(RATES[RATES.len() - 1])
    }

    /// Ao começar: o que já se mediu neste canal ou, sem medida, menos do que o melhor se ele
    /// demora a responder. A primeira imagem é grande e numa rede fraca tardava segundos.
    pub fn begin(&mut self, fits: u32, rtt: Option<Duration>, internet: bool) {
        let rate = match (fits, rtt) {
            (1.., _) => Quality::fitting(fits),
            (_, Some(rtt)) if rtt > FAR => 2500,
            (_, Some(rtt)) if rtt > DISTANT => 5000,
            // Pela internet, mesmo perto, o envio de uma casa raramente leva o melhor.
            _ if internet => 5000,
            _ => return,
        };
        self.settle(rate);
        if fits == 0 {
            self.steady = PROBE;
        }
    }

    /// A rede só leva `kbps`: desce de uma vez para o que lá cabe.
    pub fn fit(&mut self, kbps: u32) {
        if self.climbed.is_some_and(|at| at.elapsed() < STRUGGLING) {
            self.steady = (self.steady * 2).clamp(STEADY, MAX_STEADY);
        } else {
            self.steady = self.steady.max(STEADY);
        }
        self.settle(Quality::fitting(kbps));
        self.failed = Some(Instant::now());
    }

    fn settle(&mut self, rate: u32) {
        self.step = self.step.max(RATES.iter().position(|known| *known <= rate).unwrap_or(RATES.len() - 1));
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

    #[tokio::test(start_paused = true)]
    async fn quality_starts_and_drops_to_what_the_network_takes() {
        let start = |fits, rtt| {
            let mut quality = Quality::default();
            quality.begin(fits, rtt, false);
            quality.rate()
        };
        let mut away = Quality::default();
        away.begin(0, Some(Duration::from_millis(5)), true);
        assert_eq!((away.rate(), away.steady), (5000, PROBE), "pela internet começa moderado e sobe cedo");
        let ms = |ms| Some(Duration::from_millis(ms));
        assert_eq!((start(0, None), start(0, ms(5)), start(0, ms(50)), start(0, ms(200))), (20000, 20000, 5000, 2500));
        // O que se mediu vale mais do que a demora.
        assert_eq!((start(1300, ms(5)), start(30_000, ms(200))), (1000, 20000));
        let mut quality = Quality::default();
        quality.fit(3500);
        assert_eq!((quality.rate(), quality.steady), (2500, STEADY), "desce de uma vez");
        quality.climb();
        quality.fit(3500);
        assert_eq!((quality.rate(), quality.steady), (2500, STEADY * 2), "não coube: espera mais");
    }
}
