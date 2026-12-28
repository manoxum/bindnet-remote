//! Uma janela de administrador no computador controlado.
use super::*;
use crate::hub::Event;

async fn blocked(computer: &Computer) -> bool {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| {
        let _ = send.send(hub.peers[ID].blocked);
    })));
    receive.await.unwrap()
}

#[tokio::test]
async fn an_admin_window_sends_the_pointer_home_and_leaves_nothing_pressed() {
    let (a, mut b) = pair(("send", "receive")).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(29, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, true)));
    b.input(Input::Blocked(true));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)));
    assert!(blocked(&a).await);
    // O ponteiro voltou: o que se faz em `a` já não chega a `b`.
    a.input(Input::Key(30, true));
    settle().await;
    assert!(!b.did().contains(&Act::Key(30, true)));
    // Volta a entrar: mexe o rato, mas não as teclas.
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(31, true));
    settle().await;
    assert!(!b.did().iter().any(|act| matches!(act, Act::Key(..))));
    b.input(Input::Blocked(false));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)), "a largada recusada repete-se");
    assert!(!blocked(&a).await);
}
