//! Mexer numa janela de administrador: só quem foi autorizado assina, e os outros não ficam sem rato.
use super::*;
use crate::hub::uac::{AUTHORIZED, keys};

fn challenge(session: u8) -> Vec<u8> {
    [3].into_iter().chain([session; 16]).collect()
}

async fn look<T: Send + 'static>(computer: &Computer, ask: impl FnOnce(&mut crate::hub::Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| drop(send.send(ask(hub))))));
    receive.await.unwrap()
}

async fn inside(name: &str) -> (Computer, Computer) {
    let (a, mut b) = pair(("send", "receive")).await;
    let dir = std::env::temp_dir().join(format!("bindnet-assina-{name}-{}", std::process::id()));
    look(&a, move |hub| hub.dir = dir).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    b.did();
    b.input(Input::Blocked(Barrier::Window));
    b.input(Input::Uac(challenge(7)));
    settle().await;
    (a, b)
}

#[tokio::test]
async fn an_authorized_computer_signs_while_the_window_lasts() {
    let (a, mut b) = inside("fica").await;
    let key = look(&a, |hub| keys::identity(&hub.dir, ID).unwrap().public()).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![key]);
    assert!(!blocked(&a).await, "não se avisa quem pode mexer nela");
    a.input(Input::Key(30, true));
    settle().await;
    assert!(look(&b, |hub| hub.uac.proven.contains(ID)).await);
    assert!(!b.did().contains(&Act::Key(30, true)), "vai pelo ajudante e não por aqui");
    b.input(Input::Uac(vec![]));
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    a.input(Input::Key(31, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(31, true)), "volta aos gestos comuns");
}

#[tokio::test]
async fn one_who_was_not_authorized_keeps_the_mouse() {
    AUTHORIZED.with_borrow_mut(Vec::clear);
    let (a, mut b) = inside("fora").await;
    a.input(Input::Motion(1.0, 0.0));
    settle().await;
    assert!(blocked(&a).await, "fica a saber que não pode");
    b.input(Input::Uac(challenge(8)));
    settle().await;
    b.did();
    a.input(Input::Button(272, true));
    a.input(Input::Key(30, true));
    settle().await;
    let did = b.did();
    assert!(did.contains(&Act::Button(272, true)), "clica noutra janela para sair dela");
    assert!(!did.contains(&Act::Key(30, true)));
}

#[tokio::test]
async fn leaving_ends_what_was_signed() {
    let (a, b) = inside("sai").await;
    let key = look(&a, |hub| keys::identity(&hub.dir, ID).unwrap().public()).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![key]);
    a.input(Input::Key(29, true));
    settle().await;
    assert!(look(&b, |hub| hub.uac.proven.contains(ID)).await);
    a.input(Input::Deactivated);
    settle().await;
    assert!(!look(&b, |hub| hub.uac.proven.contains(ID)).await, "o canal do ajudante fecha e ele larga tudo");
}

/// O Ctrl largou-se já assinado: a confirmação dos gestos comuns não o volta a premir.
#[tokio::test]
async fn a_key_held_before_signing_does_not_come_back() {
    let (a, mut b) = inside("volta").await;
    let key = look(&a, |hub| keys::identity(&hub.dir, ID).unwrap().public()).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![key]);
    b.input(Input::Uac(vec![]));
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    a.input(Input::Key(29, true));
    settle().await;
    b.input(Input::Uac(challenge(9)));
    settle().await;
    a.input(Input::Key(29, false));
    b.input(Input::Uac(vec![]));
    settle().await;
    b.did();
    look(&a, |hub| hub.holds_tick()).await;
    settle().await;
    assert!(!b.did().contains(&Act::Key(29, true)));
}
