//! Cada imagem sai aos poucos quando, de rajada, fazia os gestos esperar por ela no router.
use std::time::Duration;

use crate::quic::rhythm::base::Base;
use tokio::time::{Instant, sleep_until};

/// O que os gestos podem demorar além do percurso sem se mexer na imagem.
const SLACK: Duration = Duration::from_millis(3);
/// De quanto em quanto se olha.
const LOOK: Duration = Duration::from_millis(250);
/// Nunca mais devagar do que isto, em relação ao que a imagem precisa: senão atrasava-se ela.
const SPARE: f64 = 1.2;
/// A partir daqui já não se nota: vai de uma vez.
const FREE: f64 = 8.0;
/// O mais que uma imagem demora a sair, seja qual for o ritmo: menos do que o intervalo até à seguinte.
/// O ritmo aprende-se do que saiu; com o ecrã quase parado era tão pouco que a seguinte ficava segundos presa.
const LONGEST: Duration = Duration::from_millis(14);
/// Menos do que um pacote só dava trabalho.
const PIECE: usize = 1200;

pub struct Drip {
    /// Bytes por segundo; infinito é de uma vez.
    rate: f64,
    base: Base,
    looked: Instant,
    /// Bytes desde a última vez que se olhou, e quando sai o pedaço seguinte.
    poured: usize,
    next: Instant,
}

impl Drip {
    pub fn new() -> Drip {
        let now = Instant::now();
        Drip { rate: f64::INFINITY, base: Base::new(now.into_std()), looked: now, poured: 0, next: now }
    }

    /// Vai sair uma imagem de `size` bytes; `delay` é o que os gestos demoram agora, ida e volta.
    pub fn picture(&mut self, size: usize, delay: Duration) {
        let (now, elapsed) = (Instant::now(), self.looked.elapsed());
        if elapsed >= LOOK {
            let needed = self.poured as f64 / elapsed.as_secs_f64();
            self.base.learn(now.into_std(), delay);
            self.adjust(needed, delay.saturating_sub(self.base.get()));
            (self.looked, self.poured) = (now, 0);
        }
        self.poured += size;
        self.rate = self.rate.max(size as f64 / LONGEST.as_secs_f64());
    }

    fn adjust(&mut self, needed: f64, extra: Duration) {
        let rate = match (extra > SLACK, self.rate.is_finite()) {
            (true, true) => self.rate * 0.7,
            (true, false) => needed * FREE / 2.0,
            (false, _) => self.rate * 1.15,
        };
        self.rate = if rate > needed * FREE { f64::INFINITY } else { rate.max(needed * SPARE) };
    }

    /// Quanto se entrega de cada vez.
    pub fn piece(&self) -> usize {
        if self.rate.is_finite() { ((self.rate / 1000.0) as usize).max(PIECE) } else { usize::MAX }
    }

    /// Espera pela vez do pedaço a seguir a um de `size` bytes.
    pub async fn turn(&mut self, size: usize) {
        if self.rate.is_finite() {
            self.next = self.next.max(Instant::now()) + Duration::from_secs_f64(size as f64 / self.rate.max(1.0));
            sleep_until(self.next).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::advance;

    use super::*;

    const PICTURE: usize = 10_000;

    /// Meio segundo de imagens, com os gestos a demorar isto.
    async fn show(drip: &mut Drip, delay: u64) {
        for _ in 0..30 {
            drip.picture(PICTURE, Duration::from_millis(delay));
            advance(Duration::from_micros(16_667)).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn pictures_slow_down_only_while_gestures_wait() {
        let mut drip = Drip::new();
        show(&mut drip, 20).await;
        assert_eq!(drip.piece(), usize::MAX);
        for _ in 0..8 {
            show(&mut drip, 32).await;
        }
        // Nunca abaixo do que a imagem precisa: cabe sempre no intervalo até à seguinte.
        let start = Instant::now();
        let mut left = PICTURE;
        while left > 0 {
            let piece = drip.piece().min(left);
            drip.turn(piece).await;
            left -= piece;
        }
        let took = start.elapsed();
        assert!(took > Duration::from_millis(10) && took < Duration::from_millis(17), "{took:?}");
        for _ in 0..20 {
            show(&mut drip, 20).await;
        }
        assert_eq!(drip.piece(), usize::MAX);
    }

    /// Quanto demora a sair uma imagem deste tamanho.
    async fn leaves(drip: &mut Drip, size: usize) -> Duration {
        let (start, mut left) = (Instant::now(), size);
        while left > 0 {
            let piece = drip.piece().min(left);
            drip.turn(piece).await;
            left -= piece;
        }
        start.elapsed()
    }

    #[tokio::test(start_paused = true)]
    async fn a_picture_after_a_quiet_screen_is_not_held_back() {
        let mut drip = Drip::new();
        show(&mut drip, 3).await;
        // Quase nada a mexer, num Wi-Fi que oscila: saíam poucos bytes, e o ritmo descia com eles.
        for _ in 0..40 {
            drip.picture(1_500, Duration::from_millis(12));
            advance(Duration::from_millis(250)).await;
        }
        drip.picture(30_000, Duration::from_millis(12));
        let took = leaves(&mut drip, 30_000).await;
        assert!(took < Duration::from_millis(17), "{took:?}");
    }
}
