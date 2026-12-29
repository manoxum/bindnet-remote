//! Um só rato: quem controla arrasta, no computador controlado, a janela que quer trazer.
use super::*;
use crate::appwindow::system::Moved;
use crate::hub::appwindow::SEEN_THERE;

fn system(b: &Computer, moved: Moved) {
    let _ = b.events.send(Event::Window(moved));
}

fn dropped(injected: bool) -> Moved {
    Moved::Dropped { window: WINDOW, sides: vec![Side::Left], injected }
}

/// `a` prime o botão em `b`, o sistema de `b` vê o arrasto começar, e `a` larga.
async fn drag(a: &Computer, b: &Computer) {
    a.input(Input::Button(272, true));
    settle().await;
    system(b, Moved::Started { injected: true });
    settle().await;
    a.input(Input::Button(272, false));
    settle().await;
    system(b, dropped(true));
    settle().await;
}

#[tokio::test(start_paused = true)]
async fn the_node_that_drags_gets_the_window() {
    let (a, b) = entered().await;
    drag(&a, &b).await;
    assert!(look(&a, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test(start_paused = true)]
async fn an_injected_drag_without_its_hand_goes_nowhere() {
    let (a, b) = entered().await;
    system(&b, Moved::Started { injected: true });
    system(&b, dropped(true));
    settle().await;
    // Sem sequer se ter visto começar.
    system(&b, dropped(true));
    settle().await;
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test(start_paused = true)]
async fn a_revoked_node_gets_nothing_by_dragging() {
    let (a, mut b) = entered().await;
    a.input(Input::Button(272, true));
    settle().await;
    system(&b, Moved::Started { injected: true });
    settle().await;
    b.change(|node| node.screen = false);
    settle().await;
    system(&b, dropped(true));
    settle().await;
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await);
}

#[tokio::test(start_paused = true)]
async fn a_node_already_seeing_the_screen_is_told_why() {
    let (a, b) = entered().await;
    let _shown = viewer(&a).await;
    drag(&a, &b).await;
    assert!(look(&b, |hub| hub.window_notice() == SEEN_THERE).await);
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await);
}
