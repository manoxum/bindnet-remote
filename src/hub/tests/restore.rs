use super::*;
use crate::ipc::Ask;

/// Corta a ligação no computador `a`, volta a ligar e diz se ele voltou a pedir o monitor.
async fn comes_back(a: &Computer, b: &Computer) -> bool {
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.lose(ID))));
    connect_by(a, b, "usb").await;
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = a.events.send(Event::Look(Box::new(move |hub| drop(tell.send(hub.peers[ID].offered)))));
    told.await.unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_extra_monitor_comes_back_only_when_asked_to() {
    let (mut a, b) = pair(("send", "receive")).await;
    a.change(|node| node.display = "send".into());
    let _ = a.events.send(Event::Ask(Ask::Extend { node: ID.into() }));
    settle().await;
    assert!(!comes_back(&a, &b).await, "desligado não repõe");
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.restore.on = true)));
    assert!(comes_back(&a, &b).await, "ligado repõe o que foi aberto");
    // Acabada a sessão no painel, já não volta.
    a.change(|node| node.display.clear());
    a.change(|node| node.display = "send".into());
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.restore.on = true)));
    assert!(!comes_back(&a, &b).await);
}
