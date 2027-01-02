//! Um ficheiro do nó mostrado no HDMI, levado com o rato para fora da janela: portátil | vizinho | HDMI (nó).
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::time::sleep;

use super::within::{arrives, at, button, mouse, point, within};
use super::*;
use crate::appwindow::protocol::VIEWER_MARK;
use crate::appwindow::system::Moved;
use crate::dropzone::{Aim, DROPPED, GHOSTS, SPOT, Spot, TAKES, land};
use crate::hub::tests::edgedrop::tree;

/// Pega num ficheiro lá dentro e leva-o até à porta da esquerda.
fn pull(a: &Computer, dir: &Path) {
    TAKES.set(true);
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    point(a, 32768);
    button(a, true);
    point(a, 300);
}

/// O nó dá pelo arrasto encostado à porta, e apanha-o.
fn caught(shown: &Computer) {
    let _ = shown.events.send(Event::Window(Moved::Held(Side::Left)));
}

/// Empurra a borda do HDMI; a extensão confirma que há um botão premido, se se lhe perguntar.
fn push(a: &Computer) {
    a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
    let _ = a.events.send(Event::Window(Moved::Held(Side::Left)));
}

/// Quantas referências seguiram o ponteiro daqui, e quantas se mostraram noutro computador.
fn ghosts() -> (usize, usize) {
    GHOSTS.with_borrow(|all| (all.iter().filter(|ghost| ghost.1).count(), all.iter().filter(|ghost| !ghost.1).count()))
}

async fn clean(computers: &[&Computer]) -> bool {
    settle().await;
    for computer in computers {
        if !look(computer, |hub| !hub.carrying_anything()).await {
            return false;
        }
    }
    true
}

async fn target(a: &Computer) -> Option<String> {
    look(a, |hub| hub.pilot.target()).await
}

/// A janela do nó, debaixo do ponteiro.
fn over_the_window() {
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: Instant::now(), local: true, shows: Aim::shown_by(&format!("{VIEWER_MARK}nó")) }));
}

fn pointed(dir: &Path) {
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
}

fn nothing_sent(dir: &Path) -> bool {
    !at(dir, "vizinho").exists() && !at(dir, "a").exists() && !dir.join("apontada/nota.txt").exists() && !dir.join("no/downloads/nota.txt").exists()
}

mod lands;
mod stays;
