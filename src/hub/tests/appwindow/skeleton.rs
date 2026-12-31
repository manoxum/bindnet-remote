//! A janela que atravessa como esqueleto: só passa onde for largada, pelos acordos de sempre.
use std::time::Duration;

use tokio::time::sleep;

use super::*;
use crate::appwindow::system::{LIFTED, Moved, PUT};
use crate::dropzone::{GHOSTS, TAKES};

fn window(computer: &Computer, moved: Moved) {
    let _ = computer.events.send(Event::Window(moved));
}

/// Os dois controlam-se e veem o ecrã um do outro.
async fn mutual() -> (Computer, Computer) {
    TAKES.set(true);
    let (mut a, mut b) = pair(("both", "both")).await;
    a.change(|node| node.screen = true);
    b.change(|node| node.screen = true);
    settle().await;
    (a, b)
}

#[tokio::test]
async fn the_skeleton_goes_along_and_the_window_only_passes_where_dropped() {
    let (a, b) = mutual().await;
    window(&a, Moved::Started { injected: false });
    window(&a, Moved::Pushed { window: WINDOW, side: Side::Right, injected: false });
    settle().await;
    assert_eq!(LIFTED.get(), 1);
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    window(&a, Moved::Held(Side::Right));
    // Mais do que o tempo em que um largar ainda não conta.
    sleep(Duration::from_millis(400)).await;
    assert!(GHOSTS.with_borrow(|all| matches!(&all[..], [(label, false)] if label.starts_with("Notas · "))));
    assert!(!look(&b, |hub| hub.peers[ID].frameless).await, "antes de largar não se abre nada");
    a.input(Input::Button(272, false));
    sleep(Duration::from_millis(200)).await;
    assert!(look(&b, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test]
async fn the_window_comes_along_with_the_mouse_that_was_dragging_it_there() {
    TAKES.set(true);
    let (a, b) = entered().await;
    a.input(Input::Button(272, true));
    a.input(Input::Motion(-5000.0, 0.0));
    settle().await;
    window(&b, Moved::Started { injected: true });
    window(&b, Moved::Pushed { window: WINDOW, side: Side::Left, injected: true });
    sleep(Duration::from_millis(400)).await;
    assert!(GHOSTS.with_borrow(|all| matches!(&all[..], [(_, true)])));
    a.input(Input::Button(272, false));
    sleep(Duration::from_millis(200)).await;
    assert!(look(&a, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test]
async fn without_the_way_back_the_window_is_not_lifted() {
    TAKES.set(true);
    let (a, b) = entered().await;
    // `a` controla `b`, mas `b` não controla `a`: uma janela de `a` não pode ser vista lá.
    window(&a, Moved::Started { injected: false });
    window(&a, Moved::Pushed { window: WINDOW, side: Side::Right, injected: false });
    settle().await;
    assert_eq!(LIFTED.get(), 0);
    drop(b);
}

#[tokio::test]
async fn back_home_the_window_stays_in_hand_and_is_put_where_dropped() {
    let (a, b) = mutual().await;
    window(&a, Moved::Started { injected: false });
    window(&a, Moved::Pushed { window: WINDOW, side: Side::Right, injected: false });
    settle().await;
    for _ in 0..2 {
        a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
        window(&a, Moved::Held(Side::Right));
        settle().await;
        a.input(Input::Motion(-5000.0, 0.0));
        settle().await;
    }
    // Ida, casa, ida, casa: duas referências lá e duas aqui.
    assert_eq!(GHOSTS.with_borrow(|all| all.iter().map(|ghost| ghost.1).collect::<Vec<_>>()), [false, true, false, true]);
    crate::dropzone::land();
    settle().await;
    assert_eq!(PUT.get(), WINDOW);
    assert!(!look(&b, |hub| hub.peers[ID].frameless).await, "largada em casa, lá não se abre nada");
}

#[tokio::test]
async fn the_window_brought_by_the_other_mouse_can_go_and_come_again() {
    TAKES.set(true);
    let (a, b) = entered().await;
    a.input(Input::Button(272, true));
    a.input(Input::Motion(-5000.0, 0.0));
    settle().await;
    window(&b, Moved::Started { injected: true });
    window(&b, Moved::Pushed { window: WINDOW, side: Side::Left, injected: true });
    settle().await;
    // O rato de `a` volta a `b` sem largar: o esqueleto passa a seguir o ponteiro lá.
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    assert_eq!(GHOSTS.with_borrow(Vec::len), 2);
    a.input(Input::Button(272, false));
    settle().await;
    sleep(Duration::from_millis(200)).await;
    assert_eq!(PUT.get(), WINDOW, "largada em `b`, fica onde foi largada");
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test]
async fn brought_taken_back_and_shoved_again_the_window_comes_again() {
    TAKES.set(true);
    let (a, b) = entered().await;
    a.input(Input::Button(272, true));
    a.input(Input::Motion(-5000.0, 0.0));
    settle().await;
    window(&b, Moved::Started { injected: true });
    window(&b, Moved::Pushed { window: WINDOW, side: Side::Left, injected: true });
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    // Em `b` não há botão no sistema: só o caminho do rato diz que empurrou a borda.
    for round in 0..2 {
        a.input(Input::Motion(600.0, 0.0));
        a.input(Input::Motion(-5000.0, 0.0));
        settle().await;
        let ghosts = GHOSTS.with_borrow(|all| all.iter().map(|ghost| ghost.1).collect::<Vec<_>>());
        assert_eq!(ghosts.len(), 3 + 2 * round, "{ghosts:?}");
        assert_eq!(ghosts.last(), Some(&true), "o esqueleto volta a casa com o rato");
        a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
        settle().await;
    }
}
