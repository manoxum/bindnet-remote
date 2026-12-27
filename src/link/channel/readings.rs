//! O que se sabe de um canal: atraso, débito e o que está a passar.
use std::time::Duration;

use super::Link;
use crate::link::health::{SILENT_AFTER, STALE_AFTER, UNKNOWN};
use crate::link::meter::Rate;

impl Link {
    /// Tempo de ida e volta suavizado.
    pub fn rtt(&self) -> Duration {
        self.measured().unwrap_or(UNKNOWN)
    }

    /// `None` até à primeira medição.
    pub fn measured(&self) -> Option<Duration> {
        self.health.rtt()
    }

    /// O que está a passar agora.
    pub fn rate(&self) -> Rate {
        self.meter.rate()
    }

    /// Tempo de ida e volta com o canal livre.
    pub fn base(&self) -> Duration {
        self.health.base()
    }

    /// Ainda aberto mas calado: o meio pode ter caído sem o sistema o dizer.
    pub fn stale(&self) -> bool {
        self.health.waiting() > STALE_AFTER
    }

    /// Há uma medida por responder há mais do que o canal costuma demorar.
    pub fn silent(&self) -> bool {
        self.health.waiting() > SILENT_AFTER
    }

    /// Passou esta moldura, num sentido ou no outro.
    pub fn carried(&self, kind: u8, data: &[u8]) {
        self.carry.mark(kind, data);
    }

    /// Tipos de conteúdo que passaram há pouco, num sentido ou no outro.
    pub fn carries(&self) -> Vec<&'static str> {
        self.carry.recent()
    }
}
