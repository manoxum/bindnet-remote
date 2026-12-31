//! O que a travessia por referência recusa.
use std::path::Path;
use std::time::Duration;

use tokio::time::sleep;

use super::ghost::crossed;
use super::*;
use crate::dropzone::{GHOSTS, SPOT, Spot, TAKES, land};
use crate::hub::edgedrop::{BACK, GHOST, message};
use crate::wire::frames::CARRY;

fn send(from: &Computer, kind: u8) {
    let _ = from.events.send(Event::Look(Box::new(move |hub| {
        hub.peers.get_mut(ID).unwrap().links.send(CARRY, message(kind, 7, "nota.txt"));
    })));
}

async fn nothing_landed(dir: &Path) {
    sleep(Duration::from_millis(200)).await;
    assert!(!dir.join("apontada/nota.txt").exists() && !dir.join("apontada/pasta").exists());
}

#[tokio::test]
async fn back_without_the_button_held_is_refused() {
    let dir = tree("sem-botao");
    let (a, b) = ready(&dir, true).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    send(&b, BACK);
    settle().await;
    assert!(GHOSTS.with_borrow(Vec::is_empty));
    let _ = std::fs::remove_dir_all(dir);
}

/// `a` arrasta em `b`; `shove`: empurra a borda de `b` que dá para casa.
pub(super) async fn dragging_there(dir: &Path, shove: bool, ready_here: bool) -> (Computer, Computer) {
    TAKES.set(true);
    let (a, b) = ready(dir, true).await;
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    let store = dir.to_path_buf();
    let _ = a.events.send(Event::Look(Box::new(move |hub| {
        hub.peers[ID].clip.inbound.move_to(&store);
        hub.ready = ready_here;
    })));
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Button(272, true));
    if shove {
        a.input(Input::Motion(-5000.0, 0.0));
    }
    settle().await;
    let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
    sleep(Duration::from_millis(100)).await;
    (a, b)
}

#[tokio::test]
async fn the_node_hands_the_drag_back_and_it_lands_only_on_release() {
    let dir = tree("volta");
    let (a, _b) = dragging_there(&dir, true, true).await;
    assert!(GHOSTS.with_borrow(|all| matches!(&all[..], [(label, true)] if label.starts_with("nota.txt · "))));
    sleep(Duration::from_millis(400)).await;
    nothing_landed(&dir).await;
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("apontada/nota.txt")).await);
    let _ = std::fs::remove_dir_all(dir);
}

/// A faixa do nó apanha o arrasto mal o ponteiro toca na borda: a pessoa já não empurra mais.
#[tokio::test]
async fn a_short_shove_while_dragging_is_enough_to_bring_it_back() {
    let dir = tree("empurrao-curto");
    let (a, b) = dragging_there(&dir, false, true).await;
    a.input(Input::Motion(600.0, 0.0));
    a.input(Input::Motion(-605.0, 0.0));
    settle().await;
    // O primeiro pedido, à entrada e sem empurrão, foi recusado: o arrasto continua na mão.
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
    sleep(Duration::from_millis(200)).await;
    assert!(GHOSTS.with_borrow(|all| all.iter().any(|ghost| ghost.1)), "o que o nó apanhou tem de vir com o rato");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_plain_click_on_the_node_does_not_let_it_hand_files_over() {
    let dir = tree("clique");
    let (a, _b) = dragging_there(&dir, false, true).await;
    sleep(Duration::from_millis(400)).await;
    a.input(Input::Button(272, false));
    assert!(GHOSTS.with_borrow(Vec::is_empty));
    nothing_landed(&dir).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_release_right_as_the_reference_shows_cancels() {
    let dir = tree("cedo");
    let (a, _b) = dragging_there(&dir, true, true).await;
    a.input(Input::Button(272, false));
    nothing_landed(&dir).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn nothing_is_sent_while_the_button_is_still_held_here() {
    let dir = tree("premido");
    let (_a, _b) = crossed(&dir).await;
    // O outro lado diz que se largou antes de o largar daqui.
    land();
    nothing_landed(&dir).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_view_only_node_cannot_leave_files_here() {
    let dir = tree("so-ver");
    let (a, mut b) = ready(&dir, true).await;
    b.change(|node| node.view_only = true);
    settle().await;
    send(&a, GHOST);
    settle().await;
    assert!(GHOSTS.with_borrow(Vec::is_empty));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn becoming_view_only_with_the_reference_shown_gives_up() {
    let dir = tree("passa-a-ver");
    let (a, mut b) = crossed(&dir).await;
    b.change(|node| node.view_only = true);
    settle().await;
    a.input(Input::Button(272, false));
    settle().await;
    land();
    nothing_landed(&dir).await;
    let _ = std::fs::remove_dir_all(dir);
}
