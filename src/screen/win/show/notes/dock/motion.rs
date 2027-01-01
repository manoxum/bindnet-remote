//! O subir e o descer da doca, e o que está debaixo do rato. Puro.
use std::time::Instant;

use super::super::layout::Plan;
use super::super::scene::{Scene, Size};

/// Quantos passos leva a subir ou a descer.
const STEPS: i32 = 6;
/// Passos com o rato fora até os comandos se esconderem.
const AWAY: u32 = 18;

/// O monitor: esquerda, cima, largura e altura.
pub type Area = (i32, i32, i32, i32);

pub struct Shown {
    pub scene: Scene,
    pub plan: Plan,
    pub dots: i32,
    pub hover: Option<usize>,
    /// A altura à vista e a que se quer; 0 esconde.
    pub tall: i32,
    pub wanted: i32,
    pub away: u32,
    pub since: Instant,
    /// A pessoa pediu ao Windows que nada se mexa.
    pub calm: bool,
    /// O último pedido de UAC que se disse estar à vista.
    pub told: usize,
}

#[derive(Debug, PartialEq)]
pub struct Step {
    /// Esquerda, cima, largura e altura da janela; sem altura, esconde-se.
    pub place: [i32; 4],
    pub grew: bool,
    /// O rato mudou de botão.
    pub changed: bool,
    /// O rato saiu dos comandos há um bocado.
    pub leaves: bool,
}

impl Shown {
    /// O pedido que já cabe todo à vista e ainda não se disse.
    pub fn untold(&self) -> Option<usize> {
        let id = self.scene.ask.as_ref()?.shot.id;
        (self.tall == self.wanted && id != self.told).then_some(id)
    }

    /// Se o orbe se mexe: as ondas, ou o anel à procura. Com imagem a chegar fica quieto: cada passo obrigava o
    /// Windows a compor o ecrã outra vez, e a imagem atrasava-se.
    pub fn moves(&self) -> bool {
        !self.calm && self.scene.alone
    }

    /// A janela cresce a partir da base: nunca passa para um monitor que esteja por baixo deste.
    pub fn step(&mut self, (left, top, width, height): Area, rat: (i32, i32)) -> Step {
        let step = if self.calm { self.plan.height } else { (self.plan.height / STEPS).max(1) };
        let tall = if self.tall < self.wanted { (self.tall + step).min(self.wanted) } else { (self.tall - step).max(self.wanted) };
        let grew = std::mem::replace(&mut self.tall, tall) != tall;
        let at = (rat.0 - left, rat.1 - (top + height - tall));
        let inside = (0..width).contains(&at.0) && (0..=tall).contains(&at.1);
        self.away = if inside { 0 } else { self.away + 1 };
        let hover = self.plan.button(at).filter(|_| inside);
        let changed = std::mem::replace(&mut self.hover, hover) != hover;
        let leaves = self.scene.size == Size::Deck && self.wanted > 0 && self.away == AWAY;
        Step { place: [left, top + height - tall, width, tall], grew, changed, leaves }
    }
}
