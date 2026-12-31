//! Os dois passos da janela: crescer e cortar.
use std::time::{Duration, Instant};

use super::{CUTS, Light};
use crate::quic::rhythm::base::Base;

impl Light {
    /// Um passo que, com a rede já cheia, só faz a fila que falta para o aceite; dobra enquanto não se
    /// vê fila nenhuma, mas não perto do último corte: aí já se sabe onde ela começa, e numa rede
    /// estreita a dobra enchia o router.
    pub(super) fn grow(&mut self, queue: Duration, target: Duration, base: Duration) {
        let near = self.window * 4 > self.ceiling * 3 && self.window <= self.ceiling;
        self.steps = if queue * 4 < target && !near { self.steps + 1 } else { 0 };
        let share = (target - queue).as_secs_f64() / base.as_secs_f64().max(1e-6) * f64::from(1u32 << self.steps.min(8));
        self.resize(self.window + ((self.window as f64 * share.min(0.5)) as u64).max(self.mtu));
    }

    /// Fica em trânsito o que a rede leva em `wanted`.
    pub(super) fn cut(&mut self, now: Instant, least: Duration, wanted: Duration) {
        let (first, window, cuts) = self.cutting.unwrap_or((least, self.window, 0));
        if cuts >= CUTS && least * 10 > first * 9 {
            // Já se encolheu e a demora é a mesma: é de outro aparelho, ou o percurso mudou.
            self.base = Base::new(now);
            self.base.learn(now, least);
            self.cutting = None;
            return self.resize(window);
        }
        self.ceiling = self.window.min(self.round.peak);
        (self.steps, self.cutting) = (0, Some((first, window, cuts + 1)));
        let share = (wanted.as_secs_f64() / least.as_secs_f64()).clamp(0.5, 1.0);
        // Em pacotes inteiros e sempre pelo menos um a menos: o bocado de um pacote não sai, e a
        // fila ficava abaixo do que se queria, o que fazia o passo seguinte dobrar.
        let kept = ((self.ceiling as f64 * share) as u64).div_ceil(self.mtu) * self.mtu;
        self.resize(kept.min(self.ceiling.saturating_sub(self.mtu)) + 1);
    }
}
