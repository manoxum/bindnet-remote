//! O que está premido por ordem de quem controla: repete a tecla (o Windows não repete as injetadas)
//! e larga tudo se deixar de ser confirmado.
use std::time::{Duration, Instant};

use crate::Gesture;

const DELAY: Duration = Duration::from_millis(400);
const EACH: Duration = Duration::from_millis(33);
/// Sem notícias durante isto, a ligação caiu.
pub const SILENCE: Duration = Duration::from_millis(1500);
/// Ctrl, Shift, Alt, bloqueios e Windows não se repetem.
const STILL: [u16; 9] = [0x1D, 0x2A, 0x36, 0x38, 0x3A, 0x45, 0x46, 0x5B, 0x5C];

#[derive(Default)]
pub struct Held {
    down: Vec<Gesture>,
    repeating: Option<(Gesture, Instant)>,
    heard: Option<Instant>,
}

impl Held {
    pub fn see(&mut self, gesture: Gesture, now: Instant) {
        self.heard = Some(now);
        let Some(pressed) = gesture.pressed() else { return };
        self.down.retain(|one| *one != pressed);
        if gesture == pressed {
            self.down.push(pressed);
        }
        match gesture {
            Gesture::Scan(code, _, true) => self.repeating = (!STILL.contains(&code)).then(|| (gesture, now + DELAY)),
            Gesture::Scan(..) if self.repeating.is_some_and(|(one, _)| one == pressed) => self.repeating = None,
            _ => {}
        }
    }

    pub fn is_empty(&self) -> bool {
        self.down.is_empty()
    }

    /// A tecla a repetir agora.
    pub fn due(&mut self, now: Instant) -> Option<Gesture> {
        let (gesture, at) = self.repeating.filter(|(_, at)| now >= *at)?;
        self.repeating = Some((gesture, at.max(now - EACH) + EACH));
        Some(gesture)
    }

    /// Há algo premido que já ninguém confirma.
    pub fn lapsed(&self, now: Instant) -> bool {
        !self.is_empty() && self.heard.is_none_or(|at| now.duration_since(at) >= SILENCE)
    }

    /// Estas largadas falharam: ficam por fazer.
    pub fn still(&mut self, failed: Vec<Gesture>) {
        self.down.extend(failed.into_iter().filter_map(Gesture::pressed));
    }

    /// O que falta largar, e esquece-o.
    pub fn release(&mut self) -> Vec<Gesture> {
        self.repeating = None;
        self.down.drain(..).filter_map(Gesture::lifted).collect()
    }
}
