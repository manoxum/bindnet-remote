//! O que se mediu num canal.
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::Link;
use crate::link::health::{SILENT_AFTER, STALE_AFTER, Spread, UNKNOWN};
use crate::link::meter::Rate;

impl Link {
    /// `None` até à primeira medição.
    pub fn measured(&self) -> Option<Duration> {
        self.health.rtt()
    }

    /// O meio, sem nada que diga quem está do outro lado.
    pub(super) fn label(&self) -> &'static str {
        match (self.hotspot.load(Ordering::Relaxed), self.udp, self.medium.kind) {
            (true, true, _) => "hotspot-udp",
            (true, false, _) => "hotspot",
            (_, true, "network") => "network-udp",
            (_, true, "p2p") => "p2p-udp",
            (.., kind) => kind,
        }
    }

    /// Mediana e percentil 95 das últimas medidas.
    pub fn spread(&self) -> Option<Spread> {
        self.health.spread()
    }

    /// O que conta para escolher o canal: quase todas as teclas chegam neste tempo.
    pub fn tail(&self) -> Duration {
        self.spread().map_or(UNKNOWN, |spread| spread.p95)
    }

    /// Mede-se depressa durante um instante, para comparar com outro canal (ver link/set/trial.rs).
    pub fn try_out(&self) {
        self.health.try_out();
    }

    pub fn trying(&self) -> bool {
        self.health.trying()
    }

    pub fn outcome(&self) -> Vec<Duration> {
        self.health.outcome()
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

    /// Bytes que já saíram por aqui.
    pub fn passed(&self) -> u64 {
        self.meter.passed()
    }

    /// O que se mediu que este canal leva, em kbit/s; 0 se nunca ficou cheio.
    pub fn fits(&self) -> u32 {
        self.fits.load(Ordering::Relaxed)
    }

    pub fn fitted(&self, kbps: u32) {
        self.fits.store(kbps, Ordering::Relaxed);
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
