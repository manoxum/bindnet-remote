//! O que se decide sobre cada evento do rato e do teclado verdadeiros.
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGAssociateMouseAndMouseCursorPosition, CGEvent, CGEventField, CGEventType, CGWarpMouseCursorPosition};
use tokio::sync::mpsc::UnboundedSender;

use super::awake::Awake;
use super::displays;
use super::rules::pointer::Wheel;
use super::rules::{edges, keys, modifiers};
use crate::input::edge::Area;
use crate::input::edge::borders::Borders;
use crate::input::{Grab, Input};

/// O que o fio da captura e quem a pede partilham.
pub struct Watch {
    pub inputs: UnboundedSender<Input>,
    screens: Vec<Area>,
    pub edges: Borders,
    suspended: bool,
    /// O rato e o teclado estão a ir para outro nó.
    away: Option<Awake>,
    wheels: (Wheel, Wheel),
    pub running: bool,
}

/// O cursor fica parado onde saiu, ou volta a acompanhar o rato.
pub fn attach(on: bool) {
    CGAssociateMouseAndMouseCursorPosition(on);
}

impl Watch {
    pub fn new(inputs: UnboundedSender<Input>) -> Watch {
        Watch { inputs, screens: vec![], edges: Borders::default(), suspended: false, away: None, wheels: Default::default(), running: false }
    }

    pub fn apply(&mut self, request: Grab) {
        match request {
            Grab::Edges(edges) => self.edges = edges,
            Grab::Suspend(on) => self.suspended = on,
            Grab::Again => {}
            Grab::Release(at) => {
                self.away = None;
                if let Some((x, y)) = at {
                    CGWarpMouseCursorPosition(CGPoint { x, y });
                }
                // Depois de mover: também acaba com a pausa que o sistema faz a seguir.
                attach(true);
            }
        }
    }

    pub fn look(&mut self) {
        let screens = displays::areas();
        if screens != self.screens {
            self.screens = screens;
            if let Some(all) = Area::around(self.screens.iter().copied()) {
                let _ = self.inputs.send(Input::Screen(all));
            }
        }
    }

    pub fn stopped(&mut self) {
        self.running = false;
        attach(true);
        if self.away.take().is_some() {
            let _ = self.inputs.send(Input::Deactivated);
        }
    }

    /// Verdadeiro se o evento é para outro nó, e não para este computador.
    pub fn take(&mut self, kind: CGEventType, event: &CGEvent) -> bool {
        let number = |field| CGEvent::integer_value_field(Some(event), field);
        let moved = || {
            let delta = |field| CGEvent::double_value_field(Some(event), field);
            (delta(CGEventField::MouseEventDeltaX), delta(CGEventField::MouseEventDeltaY))
        };
        if self.away.is_none() {
            // Com um botão premido está-se a arrastar alguma coisa daqui.
            if kind != CGEventType::MouseMoved || self.suspended {
                return false;
            }
            let at = CGEvent::location(Some(event));
            let Some((side, (x, y))) = edges::pushed(&self.edges, &self.screens, (at.x, at.y), moved()) else { return false };
            self.away = Some(Awake::hold());
            attach(false);
            let _ = self.inputs.send(Input::Activated { side, x, y });
            return true;
        }
        let input = match kind {
            CGEventType::MouseMoved | CGEventType::LeftMouseDragged | CGEventType::RightMouseDragged | CGEventType::OtherMouseDragged => {
                let (dx, dy) = moved();
                Input::Motion(dx as f32, dy as f32)
            }
            CGEventType::LeftMouseDown | CGEventType::LeftMouseUp => Input::Button(272, kind == CGEventType::LeftMouseDown),
            CGEventType::RightMouseDown | CGEventType::RightMouseUp => Input::Button(273, kind == CGEventType::RightMouseDown),
            CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => {
                Input::Button(272 + number(CGEventField::MouseEventButtonNumber).clamp(2, 4) as u16, kind == CGEventType::OtherMouseDown)
            }
            CGEventType::ScrollWheel => self.scroll(event),
            _ => return self.key(kind, number(CGEventField::KeyboardEventKeycode) as u16, number(CGEventField::KeyboardEventAutorepeat) != 0, event),
        };
        let _ = self.inputs.send(input);
        true
    }

    fn scroll(&mut self, event: &CGEvent) -> Input {
        let pixels = |field| CGEvent::double_value_field(Some(event), field);
        let down = self.wheels.0.steps(pixels(CGEventField::ScrollWheelEventPointDeltaAxis1));
        Input::Scroll(self.wheels.1.steps(pixels(CGEventField::ScrollWheelEventPointDeltaAxis2)), down)
    }

    /// As repetições ficam cá: quem recebe repete a tecla por si.
    fn key(&self, kind: CGEventType, key: u16, again: bool, event: &CGEvent) -> bool {
        let Some(code) = keys::from_mac(key).filter(|_| !again) else { return true };
        let changes = match kind {
            CGEventType::FlagsChanged => modifiers::changes(code, CGEvent::flags(Some(event)).0),
            _ => vec![(code, kind == CGEventType::KeyDown)],
        };
        for (code, down) in changes {
            let _ = self.inputs.send(Input::Key(code, down));
        }
        true
    }
}
