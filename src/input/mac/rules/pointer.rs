//! O que o macOS pede a quem injeta: contar os cliques e medir a roda em píxeis.
use std::time::{Duration, Instant};

/// Mais longe do que isto já é outro clique.
const NEAR: f64 = 4.0;
/// Pontos que um passo da roda (120) desliza.
const STEP: f64 = 40.0;

/// Um duplo clique é um só evento com a conta 2: sem ela, nada se abria.
#[derive(Default)]
pub struct Clicks {
    last: Option<(u16, Instant, (f64, f64))>,
    count: i64,
}

impl Clicks {
    /// A conta deste clique; `gap` é o intervalo escolhido pela pessoa no sistema.
    pub fn press(&mut self, button: u16, now: Instant, at: (f64, f64), gap: Duration) -> i64 {
        let again = self
            .last
            .is_some_and(|(before, when, (x, y))| before == button && now.duration_since(when) <= gap && (at.0 - x).abs() <= NEAR && (at.1 - y).abs() <= NEAR);
        self.count = if again { self.count + 1 } else { 1 };
        self.last = Some((button, now, at));
        self.count
    }

    /// Largar leva a mesma conta.
    pub fn count(&self) -> i64 {
        self.count.max(1)
    }
}

/// Um eixo da roda, com o que ficou por andar.
#[derive(Default)]
pub struct Wheel(f64);

impl Wheel {
    /// Píxeis inteiros; o nosso positivo desce, o do macOS sobe.
    pub fn pixels(&mut self, steps: i32) -> i32 {
        let whole = self.0 - f64::from(steps) * STEP / 120.0;
        self.0 = whole.fract();
        whole.trunc() as i32
    }

    /// O contrário, dos píxeis do sistema para os nossos passos.
    pub fn steps(&mut self, pixels: f64) -> i32 {
        let whole = self.0 - pixels * 120.0 / STEP;
        self.0 = whole.fract();
        whole.trunc() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_clicks_on_the_same_spot() {
        let (mut clicks, start, gap) = (Clicks::default(), Instant::now(), Duration::from_millis(500));
        let after = |ms| start + Duration::from_millis(ms);
        assert_eq!(clicks.press(272, after(0), (10.0, 10.0), gap), 1);
        assert_eq!(clicks.press(272, after(200), (11.0, 10.0), gap), 2);
        assert_eq!(clicks.count(), 2);
        assert_eq!(clicks.press(272, after(300), (90.0, 10.0), gap), 1, "noutro sítio");
        assert_eq!(clicks.press(273, after(400), (90.0, 10.0), gap), 1, "outro botão");
        assert_eq!(clicks.press(273, after(1200), (90.0, 10.0), gap), 1, "tarde demais");
    }

    #[test]
    fn small_steps_add_up() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.pixels(120), -40);
        assert_eq!((0..12).map(|_| wheel.pixels(-10)).sum::<i32>(), 40);
        let mut back = Wheel::default();
        assert_eq!((back.steps(-40.0), back.steps(0.5)), (120, -1));
    }
}
