use super::*;
use crate::ipc::Ask;

/// Corta a ligação no computador `a`, volta a ligar e diz (reabriu o monitor, espera pelo PIN).
async fn comes_back(a: &Computer, b: &Computer) -> (bool, bool) {
    // Uma falha longa: a última notícia da sessão aberta é antiga.
    let _ = a.events.send(Event::Look(Box::new(|hub| {
        hub.lose(ID);
        hub.restore.note(ID, |open| open.seen = 0);
    })));
    connect_by(a, b, "usb").await;
    state(a).await
}

async fn state(a: &Computer) -> (bool, bool) {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = a.events.send(Event::Look(Box::new(move |hub| {
        let _ = tell.send((hub.peers[ID].offered, hub.peers[ID].awaiting_pin));
    })));
    told.await.unwrap()
}

/// O painel diz que o outro computador conferiu o PIN.
async fn approve(a: &mut Computer, stamp: u64) {
    a.change(|node| node.restore_approved = stamp);
    settle().await;
}

async fn opened(restore: bool) -> (Computer, Computer) {
    let (mut a, b) = pair(("send", "receive")).await;
    a.change(|node| {
        node.restore = restore;
        node.display = "send".into();
    });
    let _ = a.events.send(Event::Ask(Ask::Extend { node: ID.into() }));
    settle().await;
    (a, b)
}

#[tokio::test(start_paused = true)]
async fn nothing_comes_back_without_the_pin() {
    let (mut a, b) = opened(true).await;
    assert_eq!(comes_back(&a, &b).await, (false, true), "sem PIN não se repõe: só se pede");
    sleep(Duration::from_secs(600)).await;
    assert_eq!(state(&a).await, (false, true), "nem passado muito tempo");
    approve(&mut a, 1).await;
    assert_eq!(state(&a).await, (true, false));
    // O mesmo visto outra vez não serve para a ligação seguinte.
    assert_eq!(comes_back(&a, &b).await, (false, true));
    approve(&mut a, 1).await;
    assert_eq!(state(&a).await, (false, true));
    approve(&mut a, 2).await;
    assert_eq!(state(&a).await, (true, false));
}

#[tokio::test(start_paused = true)]
async fn an_approval_out_of_turn_opens_nothing_later() {
    let (mut a, b) = opened(true).await;
    approve(&mut a, 5).await;
    assert_eq!(comes_back(&a, &b).await, (false, true));
}

#[tokio::test(start_paused = true)]
async fn switched_off_or_revoked_there_is_nothing_to_ask() {
    let (mut a, b) = opened(false).await;
    assert_eq!(comes_back(&a, &b).await, (false, false), "desligado e com falha longa não volta nem pede");

    // Acabada a sessão no painel, já não volta.
    let (mut a, b) = opened(true).await;
    a.change(|node| node.display.clear());
    a.change(|node| node.display = "send".into());
    assert_eq!(comes_back(&a, &b).await, (false, false));
}

#[tokio::test(start_paused = true)]
async fn a_short_gap_comes_back_by_itself() {
    let (mut a, b) = opened(false).await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.lose(ID))));
    connect_by(&a, &b, "usb").await;
    assert_eq!(state(&a).await, (true, false), "até cinco minutos, sem pedir nada");
    a.change(|node| node.display.clear());
    a.change(|node| node.display = "send".into());
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.lose(ID))));
    connect_by(&a, &b, "usb").await;
    assert_eq!(state(&a).await, (false, false), "acabada a sessão, não");
}
