//! Uma quebra curta deixa a janela à espera; uma longa ou o fim da sessão fecham-na.
use super::*;
use crate::screen::viewer::{self, Screen};

async fn has_window(a: &Computer) -> bool {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = a.events.send(Event::Look(Box::new(move |hub| drop(tell.send(hub.peers[ID].window.is_some())))));
    told.await.unwrap()
}

async fn open(a: &Computer) -> tokio::sync::mpsc::Receiver<tokio_tungstenite::tungstenite::Message> {
    let (screen, shown) = Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    shown
}

fn drop_link(a: &Computer) {
    let _ = a.events.send(Event::Look(Box::new(|hub| {
        hub.peers.get_mut(ID).unwrap().links.forget();
        hub.drop_out(ID);
    })));
}

#[tokio::test(start_paused = true)]
async fn a_short_drop_keeps_the_window() {
    let (a, b) = pair(("send", "receive")).await;
    let _shown = open(&a).await;
    drop_link(&a);
    sleep(Duration::from_secs(5)).await;
    assert!(has_window(&a).await);
    connect_by(&a, &b, "usb").await;
    sleep(Duration::from_secs(60)).await;
    assert!(has_window(&a).await, "de volta, o prazo já não conta");
}

#[tokio::test(start_paused = true)]
async fn a_long_drop_closes_it() {
    let (a, _b) = pair(("send", "receive")).await;
    let _shown = open(&a).await;
    drop_link(&a);
    sleep(Duration::from_secs(301)).await;
    assert!(!has_window(&a).await);
}

#[tokio::test(start_paused = true)]
async fn the_end_of_the_session_closes_a_waiting_one() {
    let (mut a, _b) = pair(("send", "receive")).await;
    let _shown = open(&a).await;
    drop_link(&a);
    a.change(|node| node.mode.clear());
    settle().await;
    assert!(!has_window(&a).await);
}
