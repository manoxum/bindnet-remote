//! Com o ecrã seguro à frente e sem autorização, ninguém entra para ficar preso: o rato fica em casa.
use super::*;

fn entered(computer: &mut Computer) -> bool {
    computer.did().iter().any(|act| matches!(act, Act::Enter(..)))
}

fn released(computer: &mut Computer) -> bool {
    computer.grabbed().iter().any(|grab| matches!(grab, Grab::Release(_)))
}

/// `b` já tinha o UAC à frente quando `a` tenta entrar pela primeira vez.
#[tokio::test]
async fn nobody_enters_a_secure_screen_and_the_edge_opens_when_it_leaves() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    push(&a).await;
    assert!(!entered(&mut b), "a entrada foi recusada");
    assert!(released(&mut a) && blocked(&a).await, "o rato voltou e sabe-se porquê");
    // Logo a seguir nem chega a sair: a borda está fechada.
    push(&a).await;
    assert!(released(&mut a) && !entered(&mut b));
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    push(&a).await;
    a.input(Input::Motion(5.0, 0.0));
    settle().await;
    let did = b.did();
    assert!(did.iter().any(|act| matches!(act, Act::Enter(..))) && did.iter().any(|act| matches!(act, Act::Motion(..))), "volta tudo");
}

/// O aviso do fim pode perder-se numa troca de canal: a borda não fica fechada para sempre.
#[tokio::test]
async fn the_edge_opens_by_itself_if_the_end_was_never_heard() {
    let (a, mut b) = pair(("send", "receive")).await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.node_blocked(ID, &[1, 1]))));
    push(&a).await;
    assert!(!entered(&mut b));
    sleep(Duration::from_millis(1100)).await;
    push(&a).await;
    assert!(entered(&mut b));
}

/// Um nó antigo só manda o primeiro byte, e uma janela de administrador nunca fecha a borda.
#[tokio::test]
async fn an_admin_window_or_an_old_node_never_closes_the_edge() {
    for notice in [&[1][..], &[1, 0]] {
        let (a, mut b) = pair(("send", "receive")).await;
        let _ = a.events.send(Event::Look(Box::new(move |hub| hub.node_blocked(ID, notice))));
        push(&a).await;
        assert!(entered(&mut b));
    }
}
