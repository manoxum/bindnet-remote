//! As últimas medidas de um canal. A média esconde os silêncios de um rádio; o percentil 95 mostra-os.
use std::time::Duration;

const SIZE: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub p50: Duration,
    pub p95: Duration,
    pub samples: usize,
}

#[derive(Default)]
pub struct Window {
    micros: [u32; SIZE],
    count: usize,
}

impl Window {
    pub fn add(&mut self, sample: Duration) {
        self.micros[self.count % SIZE] = u32::try_from(sample.as_micros()).unwrap_or(u32::MAX);
        self.count += 1;
    }

    pub fn spread(&self) -> Option<Spread> {
        let samples = self.count.min(SIZE);
        let mut sorted = self.micros;
        sorted[..samples].sort_unstable();
        let at = |percent: usize| Duration::from_micros(sorted[(samples * percent).div_ceil(100) - 1].into());
        (samples > 0).then(|| Spread { p50: at(50), p95: at(95), samples })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hiccup_is_not_the_p95_and_the_old_ones_leave() {
        let ms = Duration::from_millis;
        let mut window = Window::default();
        assert_eq!(window.spread(), None);
        window.add(ms(3));
        assert_eq!(window.spread(), Some(Spread { p50: ms(3), p95: ms(3), samples: 1 }));
        (0..31).for_each(|at| window.add(ms(if at == 5 { 200 } else { 1 })));
        assert_eq!(window.spread(), Some(Spread { p50: ms(1), p95: ms(3), samples: 32 }));
        // Um rádio que se cala a cada quarta medida: a média diria 10 ms.
        (0..64).for_each(|at| window.add(ms(if at % 4 == 0 { 36 } else { 1 })));
        assert_eq!(window.spread(), Some(Spread { p50: ms(1), p95: ms(36), samples: 32 }));
    }
}
