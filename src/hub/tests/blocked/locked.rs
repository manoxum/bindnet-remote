//! O ecrã bloqueado: quem foi autorizado fica lá e assina; os outros voltam a casa, como antes.
use super::*;
use crate::hub::uac::{AUTHORIZED, keys};

fn challenge() -> Vec<u8> {
    [4].into_iter().chain([7; 16]).collect()
}

async fn look<T: Send + 'static>(computer: &Computer, ask: impl FnOnce(&mut crate::hub::Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| drop(send.send(ask(hub))))));
    receive.await.unwrap()
}

/// `a` dentro de `b`; `b` já ouviu a chave dele e, se `authorized`, o ajudante conhece-a.
async fn locked(name: &str, authorized: bool) -> (Computer, Computer) {
    let (a, mut b) = pair(("send", "receive")).await;
    let dir = std::env::temp_dir().join(format!("bindnet-bloqueio-{name}-{}", std::process::id()));
    let key = look(&a, move |hub| {
        hub.dir = dir;
        keys::identity(&hub.dir, ID).unwrap().public()
    })
    .await;
    look(&b, move |hub| hub.peers.get_mut(ID).unwrap().trust.theirs = Some(key)).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = if authorized { vec![key] } else { vec![] });
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    b.did();
    // O canal do ajudante abre antes de se dizer que o ecrã é o seguro.
    b.input(Input::Uac(challenge()));
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    (a, b)
}

#[tokio::test]
async fn an_authorized_computer_stays_on_the_locked_screen_and_signs() {
    let (a, mut b) = locked("fica", true).await;
    assert!(!blocked(&a).await, "não se avisa quem pode mexer");
    a.input(Input::Key(2, true));
    settle().await;
    assert!(look(&b, |hub| hub.uac.proven.contains(ID)).await, "ficou lá e o que escreve vai assinado");
    assert!(!b.did().contains(&Act::Key(2, true)), "vai pelo ajudante e não por aqui");
    // O ajudante saiu (a sessão desbloqueou): volta tudo ao normal.
    b.input(Input::Uac(vec![]));
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    a.input(Input::Key(31, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(31, true)));
}

#[tokio::test]
async fn one_who_was_not_authorized_for_the_lock_goes_home() {
    let (a, mut b) = locked("fora", false).await;
    assert!(blocked(&a).await);
    a.input(Input::Key(2, true));
    settle().await;
    assert!(!look(&b, |hub| hub.uac.proven.contains(ID)).await);
    assert!(!b.did().contains(&Act::Key(2, true)), "o ponteiro foi para casa");
}

#[tokio::test]
async fn one_who_only_watches_never_signs() {
    let (a, b) = locked("ve", true).await;
    look(&b, |hub| {
        hub.peers.get_mut(ID).unwrap().node.view_only = true;
        hub.uac.proven.clear();
    })
    .await;
    a.input(Input::Key(2, true));
    settle().await;
    assert!(!look(&b, |hub| hub.uac.proven.contains(ID) || hub.uac_serves(ID)).await);
}

/// O canal do ajudante chega antes de se dizer que o ecrã é o seguro: o que estava premido larga-se
/// nessa altura, com o ecrã já a recusar, e tem de se voltar a largar depois.
#[tokio::test]
async fn a_key_held_when_the_screen_locks_is_let_go_again_after_unlocking() {
    let (a, mut b) = pair(("send", "receive")).await;
    let dir = std::env::temp_dir().join(format!("bindnet-bloqueio-presa-{}", std::process::id()));
    let key = look(&a, move |hub| {
        hub.dir = dir;
        keys::identity(&hub.dir, ID).unwrap().public()
    })
    .await;
    look(&b, move |hub| hub.peers.get_mut(ID).unwrap().trust.theirs = Some(key)).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![key]);
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(29, true));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, true)));
    b.input(Input::Uac(challenge()));
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    b.did();
    b.input(Input::Uac(vec![]));
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    assert!(b.did().contains(&Act::Key(29, false)));
}
