//! O que a extensão conta, e o que daí se faz.
use serde::Deserialize;

use super::view::View;
use super::{Shared, current, lost, state, tell};
use crate::appwindow::detect::{touching, whereabouts};
use crate::appwindow::log::note;
use crate::appwindow::system::Moved;
use crate::input::edge::Area;
use crate::input::{window_capture_allowed, window_cast};
use crate::wire::frames::Side;

#[derive(Deserialize)]
#[serde(tag = "e", rename_all = "lowercase")]
enum Heard {
    Begin {
        id: u64,
    },
    End {
        id: u64,
        x: f64,
        y: f64,
        at: [f64; 4],
        /// Desistiu-se do arrasto (Escape): acabou com o botão premido, ou onde começou.
        #[serde(default)]
        still: bool,
    },
    Window(View),
    Gone {
        id: u64,
    },
    /// Resposta a `held`: há um botão premido na borda.
    Held {
        side: String,
        held: bool,
        #[serde(default)]
        carries: bool,
        #[serde(default)]
        ghost: bool,
    },
    /// Onde se largou a referência; `cancelled`: desistiu-se.
    Spot(super::folder::Spot),
    /// Resposta a `over`.
    Over {
        pid: u32,
        over: bool,
    },
}

pub fn heard(line: &str) {
    match serde_json::from_str(line) {
        Ok(Heard::Begin { id }) => begin(id),
        Ok(Heard::End { id, x, y, at: [left, top, width, height], still }) => end(id, (x, y), Area { x: left, y: top, width, height }, still),
        Ok(Heard::Window(view)) => seen(view),
        Ok(Heard::Gone { id }) => lost(id),
        Ok(Heard::Held { side, held, carries, ghost }) => {
            super::strip::learnt(carries, ghost);
            pressed(&side, held);
        }
        Ok(Heard::Over { pid, over }) => super::strip::answered(pid, over),
        Ok(Heard::Spot(spot)) => super::strip::landed(spot),
        Err(_) if super::lift::heard(line) || super::target::asked(line) || crate::appwindow::doors::heard(line) => {}
        Err(_) => note("a extensão disse algo que não se percebe (versões diferentes?)"),
    }
}

/// A mover uma janela o botão também está premido: isso não é arrastar ficheiros.
fn pressed(side: &str, held: bool) {
    if let Some(side) = Side::from_name(side).filter(|_| held && state().moving.is_none()) {
        // O centro já sabe por que monitor o rato saiu.
        crate::appwindow::doors::at(None);
        tell(Moved::Held(side));
    }
}

fn begin(id: u64) {
    let injected = !state().remote.is_empty();
    let shared = current(id).is_some();
    // Puxada pelo visor do outro nó: continua solta.
    if shared && injected {
        return note("arrasto da janela já solta, feito pelo outro nó");
    }
    if shared {
        // Puxada pela pessoa daqui: volta a ser só daqui.
        lost(id);
    }
    state().moving = Some((id, injected));
    // Só um arrasto feito aqui tira as barreiras à captura.
    state().dragging.send_replace(!injected);
    tell(Moved::Started { injected });
}

fn end(id: u64, at: (f64, f64), screen: Area, still: bool) {
    let moving = state().moving.take();
    state().dragging.send_replace(false);
    let Some((_, injected)) = moving.filter(|(moved, _)| *moved == id) else {
        return note("fim de um arrasto que não contou (ou que atravessou como esqueleto)");
    };
    let reached: Vec<Side> = touching(at, screen).collect();
    if reached.is_empty() {
        note(&format!("janela largada longe das bordas do ecrã ({})", whereabouts(at, screen)));
        return super::lift::landed(id, at, injected, still);
    }
    crate::appwindow::doors::at(Some(at));
    let targets = state().targets.clone();
    let beside = |side: &Side| targets.contains(side) && crate::appwindow::doors::shown(screen, *side, at);
    let sides: Vec<Side> = reached.iter().copied().filter(beside).collect();
    if let Some(title) = super::lift::viewer(id).filter(|_| !sides.is_empty()) {
        tell(Moved::Mirror { title, sides, injected });
    } else if sides.is_empty() {
        note(&format!(
            "largada fora da porta, ou numa borda sem nó que possa mostrar a janela (largada em {reached:?}; recebem {targets:?}; {})",
            whereabouts(at, screen)
        ));
        super::lift::landed(id, at, injected, still);
    } else if !window_capture_allowed() {
        note("sem a autorização direta do GNOME não se capta a janela");
    } else {
        tokio::spawn(capture(id, sides, injected));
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
pub(super) async fn capture(id: u64, sides: Vec<Side>, injected: bool) {
    let Some(view) = state().seen.remove(&id) else { return note("a extensão não descreveu a janela largada") };
    match window_cast(id).await {
        Ok((node, cast)) => {
            let Some(element) = view.element(node, canvas(&view)) else {
                return note("a janela não cabe no que o GNOME entrega (maior do que o ecrã principal)");
            };
            state().shared = Some(Shared { view, element, node, _cast: cast });
            tell(Moved::Dropped { window: id as isize, sides, injected });
        }
        Err(problem) => eprintln!("janela: o GNOME não entregou a imagem da janela: {problem:#}"),
    }
}
