//! Linux (GNOME) como origem. A extensão do GNOME Shell conta o arrasto e cuida da janela; a
//! imagem é só dessa janela (`RecordWindow` do Mutter, com a autorização dada na instalação).
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;

use super::log::note;
use super::system::Moved;
use crate::input::window_capture_allowed;
use crate::wire::frames::Side;
use view::View;

mod events;
mod folder;
pub mod lift;
#[cfg(test)]
mod isolated;
mod link;
mod pointer;
pub mod strip;
mod target;
mod view;

// Nos ensaios a faixa é a fingir e ninguém pergunta pela pasta.
#[cfg_attr(test, allow(unused_imports))]
pub use folder::folder;
pub use pointer::pointer;
pub use target::{Mark, Target};

struct Shared {
    view: View,
    element: String,
    node: u32,
    /// A captura dura enquanto isto existir.
    _cast: Box<dyn std::any::Any + Send>,
}

struct State {
    /// Ordens para a extensão; `None` sem ela ligada.
    shell: Option<UnboundedSender<String>>,
    events: Option<UnboundedSender<Moved>>,
    seen: HashMap<u64, View>,
    shared: Option<Shared>,
    /// Lados com um nó que mostra janelas.
    targets: Vec<Side>,
    /// Há uma janela daqui a ser arrastada: a captura não põe barreiras nesses lados.
    dragging: watch::Sender<bool>,
    /// Botões que um nó remoto tem premidos aqui.
    remote: Vec<u16>,
    /// A janela a ser arrastada e se o botão é de um nó remoto.
    moving: Option<(u64, bool)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    let dragging = watch::channel(false).0;
    Mutex::new(State { shell: None, events: None, seen: HashMap::new(), shared: None, targets: vec![], dragging, remote: vec![], moving: None })
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `gnome-shell` 50: só nele a extensão carrega.
static SHELL_50: LazyLock<bool> = LazyLock::new(|| {
    let version = std::process::Command::new("gnome-shell").arg("--version").output();
    version.is_ok_and(|out| out.stdout.starts_with(b"GNOME Shell 50."))
});

/// Com a autorização dada na instalação, no GNOME 50.
pub fn available() -> bool {
    window_capture_allowed() && *SHELL_50
}

pub fn start() -> UnboundedReceiver<Moved> {
    let (events, waiting) = unbounded_channel();
    state().events = Some(events);
    if !available() {
        note("este computador não se anuncia como origem (falta a autorização direta, ou o GNOME não é o 50)");
    }
    if let Some(path) = link::path() {
        tokio::spawn(link::serve(path));
    }
    waiting
}

pub fn targets(sides: impl IntoIterator<Item = Side>) {
    state().targets = sides.into_iter().collect();
}

/// A arrastar uma janela, a borda deste lado não leva o rato: a janela é que vai, ao largar.
pub fn keeps(side: Side) -> bool {
    let state = state();
    strip::holds(side) || *state.dragging.borrow() && state.targets.contains(&side)
}

pub fn dragging() -> watch::Receiver<bool> {
    state().dragging.subscribe()
}

/// Um botão injetado a pedido de outro nó: um arrasto assim não solta janelas.
pub fn remote_button(code: u16, down: bool) {
    let remote = &mut state().remote;
    remote.retain(|held| *held != code);
    if down {
        remote.push(code);
    }
}

pub struct Picture {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub element: String,
}

pub fn picture(window: isize) -> Option<Picture> {
    let state = state();
    let shared = state.shared.as_ref().filter(|shared| shared.view.id == window as u64)?;
    let (width, height) = shared.view.size();
    Some(Picture { title: shared.view.title.clone(), width, height, element: shared.element.clone() })
}

fn current(window: u64) -> Option<View> {
    state().shared.as_ref().filter(|shared| shared.view.id == window).map(|shared| shared.view.clone())
}

fn release(window: u64) {
    let mut state = state();
    if state.shared.as_ref().is_some_and(|shared| shared.view.id == window) {
        state.shared = None;
    }
}

fn tell_shell(order: &str) {
    if let Some(shell) = &state().shell {
        let _ = shell.send(order.into());
    }
}

fn tell(moved: Moved) {
    if let Some(events) = &state().events {
        let _ = events.send(moved);
    }
}

fn lost(window: u64) {
    tell(Moved::Lost(window as isize));
}
