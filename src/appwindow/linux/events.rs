//! O que a extensão conta, e o que daí se faz.
use serde::Deserialize;

use super::view::View;
use super::{Shared, current, lost, state, tell};
use crate::appwindow::detect::touching;
use crate::appwindow::system::Moved;
use crate::input::edge::Area;
use crate::input::{window_capture_allowed, window_cast};
use crate::wire::frames::Side;

#[derive(Deserialize)]
#[serde(tag = "e", rename_all = "lowercase")]
enum Heard {
    Begin { id: u64 },
    End { id: u64, x: f64, y: f64, at: [f64; 4] },
    Window(View),
    Gone { id: u64 },
}

pub fn heard(line: &str) {
    match serde_json::from_str(line) {
        Ok(Heard::Begin { id }) => {
            if !state().remote.is_empty() {
                return;
            }
            // Puxada pela pessoa daqui: volta a ser só daqui.
            if current(id).is_some() {
                lost(id);
            }
            state().dragging.send_replace(true);
        }
        Ok(Heard::End { id, x, y, at: [left, top, width, height] }) => {
            let dropped = state().dragging.send_replace(false);
            let screen = Area { x: left, y: top, width, height };
            let sides: Vec<Side> = touching((x, y), screen).filter(|side| state().targets.contains(side)).collect();
            if dropped && !sides.is_empty() && window_capture_allowed() {
                tokio::spawn(capture(id, sides));
            }
        }
        Ok(Heard::Window(view)) => seen(view),
        Ok(Heard::Gone { id }) => lost(id),
        Err(_) => {}
    }
}

fn seen(view: View) {
    let mut state = state();
    match &mut state.shared {
        Some(shared) if shared.view.id == view.id => {
            let resized = shared.view.size() != view.size();
            shared.view = view.clone();
            drop(state);
            if resized {
                // O recorte muda com o tamanho: a captura é a mesma.
                recut(view.id);
                tell(Moved::Resized(view.id as isize));
            }
        }
        _ => {
            if state.seen.len() > 64 {
                state.seen.clear();
            }
            state.seen.insert(view.id, view);
        }
    }
}

fn recut(window: u64) {
    let mut state = state();
    let Some(shared) = state.shared.as_mut().filter(|shared| shared.view.id == window) else { return };
    if let Some(element) = shared.view.element(shared.node, canvas(&shared.view)) {
        shared.element = element;
    }
}

/// O fluxo de uma janela tem o tamanho do ecrã principal, em píxeis.
fn canvas(view: &View) -> (u32, u32) {
    let side = |side: i32| (f64::from(side.max(0)) * view.scale.max(1.0)).round() as u32;
    (side(view.screen[2]), side(view.screen[3]))
}

/// Abre a captura só dessa janela e só depois a entrega ao centro.
async fn capture(id: u64, sides: Vec<Side>) {
    let Some(view) = state().seen.remove(&id) else { return };
    match window_cast(id).await {
        Ok((node, cast)) => {
            let Some(element) = view.element(node, canvas(&view)) else { return };
            state().shared = Some(Shared { view, element, node, _cast: cast });
            tell(Moved::Dropped { window: id as isize, sides });
        }
        Err(problem) => eprintln!("o GNOME não entregou a imagem da janela: {problem:#}"),
    }
}
