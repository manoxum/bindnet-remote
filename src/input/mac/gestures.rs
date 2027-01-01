//! Cada gesto de quem controla, transformado nos eventos que o macOS espera.
use std::time::{Duration, Instant};

use objc2_core_graphics::CGEventType;

use super::displays;
use super::events::{self, Gesture};
use super::rules::edges::nearest;
use super::rules::pointer::{Clicks, Wheel};
use super::rules::{keys, modifiers};
use crate::input::Act;
use crate::input::edge::{Area, fence};
use crate::input::held::Held;

/// O sistema demora a dar a posição nova: em gestos seguidos conta a que pusemos.
const FRESH: Duration = Duration::from_millis(100);
/// Os monitores não se voltam a ler a cada movimento.
const STALE: Duration = Duration::from_secs(1);
/// Intervalo do duplo clique; é o do sistema quando a pessoa não o mudou.
const DOUBLE: Duration = Duration::from_millis(500);
const ENTER: u16 = 28;

#[derive(Default)]
pub struct Gestures {
    held: Held,
    clicks: Clicks,
    /// Para baixo e para o lado.
    wheels: (Wheel, Wheel),
    at: Option<(Instant, (f64, f64))>,
    screens: Option<(Instant, Vec<Area>)>,
}

impl Gestures {
    /// `None` se o sistema não aceitou.
    pub fn act(&mut self, act: Act) -> Option<()> {
        match act {
            Act::Motion(dx, dy) => {
                let (x, y) = self.position();
                self.go(fence::hold((x + f64::from(dx), y + f64::from(dy))))
            }
            Act::Point(x, y) => {
                let (_, area) = displays::main();
                self.go(fence::hold((area.x + x * (area.width - 1.0), area.y + y * (area.height - 1.0))))
            }
            Act::Enter(side, at) => {
                let all = Area::around(self.screens().iter().copied())?;
                self.go(fence::landing(all, side, at))
            }
            Act::EnterScreen(index, side, at) => match self.screens().get(usize::from(index)).copied() {
                Some(screen) => self.go(screen.inside(side, at)),
                None => self.act(Act::Enter(side, at)),
            },
            Act::Button(code, down) => self.press(code, down),
            Act::Scroll(dx, dy) => {
                // Aqui a roda positiva sobe e vai para a esquerda.
                let (down, right) = (self.wheels.0.pixels(dy), self.wheels.1.pixels(dx));
                if (down, right) == (0, 0) { Some(()) } else { events::wheel(down, right, |own| modifiers::flags(own, &self.held)) }
            }
            Act::Key(code, down) => {
                // Uma tecla que este teclado não tem não é uma falha.
                let Some(key) = keys::to_mac(code) else { return Some(()) };
                let again = down && self.held.contains(&[code]);
                self.held.set(code, down);
                events::key(key, down, again, |own| modifiers::flags(own, &self.held))
            }
            Act::Text(text) => self.write(&text),
        }
    }

    pub fn release(&mut self) {
        for act in std::mem::take(&mut self.held).release() {
            self.act(act);
        }
    }

    /// Cada linha acaba com um Enter verdadeiro.
    fn write(&mut self, text: &str) -> Option<()> {
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                self.act(Act::Key(ENTER, true))?;
                self.act(Act::Key(ENTER, false))?;
            }
            events::text(line)?;
        }
        Some(())
    }

    fn position(&self) -> (f64, f64) {
        self.at.filter(|(when, _)| when.elapsed() < FRESH).map_or_else(events::cursor, |(_, at)| at)
    }

    fn screens(&mut self) -> &[Area] {
        if self.screens.as_ref().is_none_or(|(when, _)| when.elapsed() > STALE) {
            self.screens = Some((Instant::now(), displays::areas()));
        }
        self.screens.as_ref().map_or(&[], |(_, screens)| screens)
    }

    fn go(&mut self, (x, y): (f64, f64)) -> Option<()> {
        let from = self.position();
        let to = nearest(self.screens(), x, y);
        self.at = Some((Instant::now(), to));
        // Mover com um botão premido é outro tipo de evento.
        let (kind, button) = match [272, 273, 274, 275, 276].into_iter().find(|code| self.held.contains(&[*code])) {
            None => (CGEventType::MouseMoved, 0),
            Some(272) => (CGEventType::LeftMouseDragged, 0),
            Some(273) => (CGEventType::RightMouseDragged, 1),
            Some(code) => (CGEventType::OtherMouseDragged, u32::from(code) - 272),
        };
        let clicks = if kind == CGEventType::MouseMoved { 0 } else { self.clicks.count() };
        events::mouse(Gesture { kind, button, clicks, moved: (to.0 - from.0, to.1 - from.1) }, to, |own| modifiers::flags(own, &self.held))
    }

    fn press(&mut self, code: u16, down: bool) -> Option<()> {
        let at = self.position();
        let (kind, button) = match (code, down) {
            (272, true) => (CGEventType::LeftMouseDown, 0),
            (272, false) => (CGEventType::LeftMouseUp, 0),
            (273, true) => (CGEventType::RightMouseDown, 1),
            (273, false) => (CGEventType::RightMouseUp, 1),
            (_, true) => (CGEventType::OtherMouseDown, u32::from(code) - 272),
            (_, false) => (CGEventType::OtherMouseUp, u32::from(code) - 272),
        };
        let clicks = if down { self.clicks.press(code, Instant::now(), at, DOUBLE) } else { self.clicks.count() };
        self.held.set(code, down);
        events::mouse(Gesture { kind, button, clicks, moved: (0.0, 0.0) }, at, |own| modifiers::flags(own, &self.held))
    }
}
