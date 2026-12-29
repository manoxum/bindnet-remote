//! O arrasto que atravessa: cancela-se de um lado, continua no outro, e nunca fica um botão premido.
use std::path::Path;
use std::time::Duration;

use tokio::time::sleep;

use super::*;
use crate::dragout::{MOVED_AWAY, PREPARED, SLOW};
use crate::dropzone::{CANCELLED, CARRIED, RELEASED};

const PRESS: Act = Act::Button(272, true);
const RELEASE: Act = Act::Button(272, false);

/// Até ao nó, com os ficheiros já enviados e o botão ainda premido.
async fn crossed(dir: &Path) -> (Computer, Computer) {
    let (a, b) = ready(dir, true).await;
    CARRIED.set(true);
    DROPPED.set(vec![dir.join("enviar/pasta")]);
    held(&a);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(CANCELLED.get(), 1, "o arrasto de cá é cancelado");
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    held(&a);
    sleep(Duration::from_millis(200)).await;
    (a, b)
}

#[tokio::test]
async fn the_drag_goes_on_over_there_and_the_release_drops_it() {
    let dir = tree("atravessa");
    let (a, mut b) = crossed(&dir).await;
    let files = PREPARED.with_borrow(Clone::clone);
    assert!(files.len() == 1 && files[0].len() == 1 && files[0][0].ends_with("pasta"));
    assert!(files[0][0].join("dentro").exists());
    assert!(b.did().contains(&PRESS));
    a.input(Input::Button(272, false));
    settle().await;
    let done = b.did();
    assert!(done.contains(&RELEASE) && !done.contains(&Act::Key(1, true)), "{done:?}");
    assert!(!dir.join("downloads/pasta").exists(), "quem guarda é o programa onde se largou");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn losing_control_cancels_before_releasing() {
    let dir = tree("cancela");
    let (a, mut b) = crossed(&dir).await;
    assert!(b.did().contains(&PRESS));
    a.input(Input::Deactivated);
    settle().await;
    let done = b.did();
    let at = |act: &Act| done.iter().position(|done| done == act);
    assert!(at(&Act::Key(1, true)).is_some() && at(&Act::Key(1, true)) < at(&RELEASE), "{done:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn files_that_never_cross_are_never_dragged() {
    let dir = tree("fica");
    let (a, mut b) = ready(&dir, true).await;
    CARRIED.set(true);
    DROPPED.set(vec![dir.join("enviar/pasta")]);
    held(&a);
    sleep(Duration::from_millis(300)).await;
    assert!(PREPARED.with_borrow(Vec::is_empty));
    assert!(!b.did().contains(&PRESS));
    let _ = std::fs::remove_dir_all(dir);
}

/// Os ficheiros que ficaram à espera no destino.
fn waiting(dir: &Path) -> usize {
    let nodes = std::fs::read_dir(dir.join("remote-drops")).into_iter().flatten().flatten();
    nodes.flat_map(|node| std::fs::read_dir(node.path()).into_iter().flatten()).count()
}

#[tokio::test]
async fn nothing_moves_while_the_source_window_is_getting_ready() {
    let dir = tree("parado");
    SLOW.set(600);
    let (a, mut b) = crossed(&dir).await;
    b.did();
    a.input(Input::Motion(50.0, 0.0));
    settle().await;
    assert!(!b.did().iter().any(|act| matches!(act, Act::Motion(..))), "o ponteiro não sai da janela");
    sleep(Duration::from_millis(600)).await;
    assert!(b.did().contains(&PRESS));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn never_presses_with_the_cursor_over_something_else() {
    let dir = tree("fora");
    MOVED_AWAY.set(true);
    let (_a, mut b) = crossed(&dir).await;
    assert!(!b.did().contains(&PRESS));
    assert_eq!(waiting(&dir), 0, "o lote cancelado é apagado");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn released_before_crossing_over_clears_this_side_and_drags_nothing() {
    let dir = tree("cedo");
    let (a, mut b) = ready(&dir, true).await;
    CARRIED.set(true);
    DROPPED.set(vec![dir.join("enviar/pasta")]);
    held(&a);
    sleep(Duration::from_millis(200)).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Button(272, false));
    held(&a);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(RELEASED.get(), 1);
    assert!(PREPARED.with_borrow(Vec::is_empty) && !b.did().contains(&PRESS));
    assert_eq!(waiting(&dir), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn turning_the_switch_off_halfway_cancels() {
    let dir = tree("interruptor");
    let (_a, mut b) = crossed(&dir).await;
    assert!(b.did().contains(&PRESS));
    b.change(|node| node.clipboard_files = false);
    settle().await;
    let done = b.did();
    assert!(done.contains(&Act::Key(1, true)) && done.contains(&RELEASE), "{done:?}");
    let _ = std::fs::remove_dir_all(dir);
}
