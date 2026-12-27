//! Quanto se põe em trânsito em cada ligação.
use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

use quinn::congestion::{BbrConfig, Controller, ControllerFactory};
use quinn_proto::RttEstimator;

/// Os gestos e o som são poucos e não recuam com as perdas: são eles que as têm de vencer. O
/// tecto só conta para um texto copiado muito grande.
#[derive(Clone)]
pub struct Steady;

const STEADY: u64 = 32 << 10;

impl Controller for Steady {
    fn on_congestion_event(&mut self, _: Instant, _: Instant, _: bool, _: u64) {}

    fn on_mtu_update(&mut self, _: u16) {}

    fn window(&self) -> u64 {
        STEADY
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(self.clone())
    }

    fn initial_window(&self) -> u64 {
        STEADY
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

impl ControllerFactory for Steady {
    fn build(self: Arc<Self>, _: Instant, _: u16) -> Box<dyn Controller> {
        Box::new(Steady)
    }
}

/// Fabrica o da imagem: o CUBIC toma cada perda por falta de débito e no Wi-Fi encolhia sem
/// razão; o BBR mede o que a rede leva.
pub struct Measured;

impl ControllerFactory for Measured {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        let inner = Arc::new(BbrConfig::default()).build(now, mtu);
        Box::new(Eased { usual: inner.window(), window: inner.window(), inner, mtu: mtu.into(), low: None })
    }
}

/// O BBR corta de 10 em 10 s quase tudo o que tem em trânsito, durante 200 ms, para medir o
/// atraso da rede vazia: via-se a imagem parar. Aqui fica por metade, a não ser que demore.
struct Eased {
    inner: Box<dyn Controller>,
    usual: u64,
    window: u64,
    mtu: u64,
    low: Option<Instant>,
}

/// Com metade em trânsito, entre duas imagens a rede esvazia-se na mesma e a medida faz-se; se ao
/// fim disto não se fez, vale o corte inteiro.
const ENOUGH: Duration = Duration::from_millis(500);

impl Eased {
    fn settle(&mut self, now: Instant) {
        let window = self.inner.window();
        if window > 5 * self.mtu || window > self.usual / 2 {
            (self.usual, self.window, self.low) = (window, window, None);
            return;
        }
        let since = *self.low.get_or_insert(now);
        self.window = if now.saturating_duration_since(since) < ENOUGH { self.usual / 2 } else { window };
    }
}

impl Controller for Eased {
    fn on_sent(&mut self, now: Instant, bytes: u64, last: u64) {
        self.inner.on_sent(now, bytes, last);
        self.settle(now);
    }

    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, idle: bool, rtt: &RttEstimator) {
        self.inner.on_ack(now, sent, bytes, idle, rtt);
    }

    fn on_end_acks(&mut self, now: Instant, in_flight: u64, idle: bool, largest: Option<u64>) {
        self.inner.on_end_acks(now, in_flight, idle, largest);
        self.settle(now);
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persistent: bool, lost: u64) {
        self.inner.on_congestion_event(now, sent, persistent, lost);
        self.settle(now);
    }

    fn on_mtu_update(&mut self, mtu: u16) {
        self.mtu = mtu.into();
        self.inner.on_mtu_update(mtu);
    }

    fn window(&self) -> u64 {
        self.window
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Eased { inner: self.inner.clone_box(), ..*self })
    }

    fn initial_window(&self) -> u64 {
        self.inner.initial_window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
#[path = "rhythm_tests.rs"]
mod tests;
