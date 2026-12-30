//! Os gestos do visor, presos à janela solta, e o tempo em que ela está assinalada.
use super::{current, release, tell_shell};
use crate::appwindow::origin::Gesture;
use crate::input::Act;

pub struct Target {
    window: u64,
}

impl Target {
    pub fn new(window: isize) -> Target {
        Target { window: window as u64 }
    }

    /// Um apontar devolve-se já em fração do ecrã principal; um botão ou uma roda só contam com a
    /// janela à frente, e uma tecla só com o teclado nela. Largar passa sempre.
    pub fn take(&mut self, gesture: Gesture) -> Option<Act> {
        let view = current(self.window)?;
        match gesture {
            Gesture::Point(x, y) => view.on_screen(x, y).map(|(x, y)| Act::Point(x, y)),
            Gesture::Button(code, down) => {
                if down && !view.top {
                    // Alguém passou à frente: este clique perde-se e a janela volta a subir.
                    tell_shell(r#"{"c":"activate"}"#);
                    return None;
                }
                Some(Act::Button(code, down))
            }
            Gesture::Scroll(dx, dy) => view.top.then_some(Act::Scroll(dx, dy)),
            Gesture::Key(code, down) => (!down || view.focused).then_some(Act::Key(code, down)),
        }
    }

    pub fn release(&mut self) {}

    /// `width`, `height`: píxeis da janela no destino; a extensão limita ao que cabe aqui.
    pub fn resize(&mut self, width: u16, height: u16) {
        if let Some(view) = current(self.window) {
            let logical = |side: u16| (f64::from(side) / view.scale.max(1.0)).round() as u32;
            tell_shell(&format!(r#"{{"c":"resize","w":{},"h":{}}}"#, logical(width), logical(height)));
        }
    }
}

/// Enquanto existir, a extensão mantém o contorno e a janela à frente.
pub struct Mark {
    window: u64,
}

impl Mark {
    pub fn new(window: isize) -> Mark {
        let window = window as u64;
        tell_shell(&format!(r#"{{"c":"watch","id":{window}}}"#));
        Mark { window }
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        tell_shell(r#"{"c":"unwatch"}"#);
        release(self.window);
    }
}

#[derive(serde::Deserialize)]
struct Asked {
    e: String,
    id: u64,
}

/// «Desvincular» na faixa lateral: a janela volta a ser só daqui. `true`: era este aviso.
pub(super) fn asked(line: &str) -> bool {
    let Ok(Asked { e, id }) = serde_json::from_str::<Asked>(line) else { return false };
    if e == "unlink" {
        super::lost(id);
    }
    e == "unlink"
}
