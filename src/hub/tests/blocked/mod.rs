//! O ecrã seguro e as janelas de administrador no computador controlado.
use super::*;
use crate::hub::Event;
use crate::input::Barrier;

mod enrol;
mod locked;
mod refuse;
mod signed;
mod unlock;
mod unseen;
mod viewed;
mod wall;

/// Empurra o rato de `a` contra a borda de `b`.
async fn push(a: &Computer) {
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
}

async fn blocked(computer: &Computer) -> bool {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| {
        let _ = send.send(hub.peers[ID].blocked);
    })));
    receive.await.unwrap()
}

#[tokio::test]
async fn the_secure_screen_sends_the_pointer_home_and_leaves_nothing_pressed() {
    let (a, mut b) = pair(("send", "receive")).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(29, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, true)));
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)));
    assert!(blocked(&a).await);
    // O ponteiro voltou: o que se faz em `a` já não chega a `b`.
    a.input(Input::Key(30, true));
    settle().await;
    assert!(!b.did().contains(&Act::Key(30, true)));
    // Volta a empurrar contra a borda: não fica preso num ecrã que recusa tudo.
    push(&a).await;
    a.input(Input::Motion(5.0, 0.0));
    settle().await;
    assert!(!b.did().iter().any(|act| !matches!(act, Act::Key(29, false))), "nem entra nem mexe");
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)), "a largada recusada repete-se");
    assert!(!blocked(&a).await);
}

/// Com o foco numa janela de administrador, é o rato que deixa sair dela.
#[tokio::test]
async fn an_admin_window_keeps_the_pointer_so_it_can_click_away() {
    let (a, mut b) = pair(("send", "receive")).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(29, true));
    settle().await;
    b.did();
    b.input(Input::Blocked(Barrier::Window));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)), "nada fica premido");
    assert!(blocked(&a).await, "o outro fica a saber");
    a.input(Input::Motion(5.0, 0.0));
    a.input(Input::Button(272, true));
    a.input(Input::Button(272, false));
    a.input(Input::Key(30, true));
    settle().await;
    let did = b.did();
    assert!(did.iter().any(|act| matches!(act, Act::Motion(..))), "o ponteiro não foi para casa");
    assert!(did.contains(&Act::Button(272, true)) && did.contains(&Act::Button(272, false)));
    assert!(!did.contains(&Act::Key(30, true)), "as teclas iam para a janela de administrador");
    b.input(Input::Blocked(Barrier::None));
    a.input(Input::Key(31, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(31, true)));
    assert!(!blocked(&a).await);
}
