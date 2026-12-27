//! Quanto se põe em trânsito em cada ligação.
use std::any::Any;
use std::sync::Arc;
use std::time::Instant;

use quinn::congestion::{Controller, ControllerFactory};

pub mod base;
mod light;

use light::Light;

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

/// Fabrica o do resto: imagem, ficheiros e serviços.
pub struct Measured;

impl ControllerFactory for Measured {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Light::new(now, mtu))
    }
}

#[cfg(test)]
mod tests;
