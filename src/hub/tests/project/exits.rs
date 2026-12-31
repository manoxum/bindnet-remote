//! Com um só ecrã, o nó cobre tudo: as saídas de `hub/screens/exit.rs`.
use std::time::Duration;

use super::*;
use crate::screen::viewer;
use crate::wire::frames::{KEY, Side, VIEW};
use crate::wire::messages::{ViewRequest, encode};

/// `a` com um só ecrã, a projetar `b`, com a janela aberta; o que chega à janela.
async fn alone() -> (Computer, Computer, tokio::sync::mpsc::Receiver<tokio_tungstenite::tungstenite::Message>) {
    let (mut a, b) = pair(("send", "receive")).await;
    a.change(|node| node.screen = true);
    monitors(&a, &["eDP-1"]);
    settle().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "eDP-1"))));
    let (screen, shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    assert_eq!(projected(&a).await, 1, "com um só ecrã já se pode projetar");
    (a, b, shown)
}

async fn projected(a: &Computer) -> usize {
    look(a, |hub| hub.projected.len()).await
}

fn key(a: &Computer, down: u8) {
    let data = vec![0, 1, down];
    let _ = a.events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind: KEY, data }));
}

#[tokio::test(start_paused = true)]
async fn holding_escape_ends_the_projection_and_a_tap_does_not() {
    let (a, _b, _shown) = alone().await;
    key(&a, 1);
    key(&a, 0);
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(projected(&a).await, 1);
    key(&a, 1);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(projected(&a).await, 0);
}

#[tokio::test(start_paused = true)]
async fn closing_the_window_gives_the_monitor_back() {
    let (a, _b, _shown) = alone().await;
    let _ = a.events.send(Event::Viewer(viewer::Event::Closed { node: ID.into(), window: 1 }));
    settle().await;
    assert_eq!(projected(&a).await, 0);
}

#[tokio::test(start_paused = true)]
async fn ending_the_agreement_ends_the_projection_even_with_the_external_screen() {
    let (mut a, _b, _shown) = alone().await;
    a.change(|node| {
        node.mode.clear();
        node.display = "receive".into();
    });
    settle().await;
    assert_eq!(projected(&a).await, 0);
}

#[tokio::test(start_paused = true)]
async fn a_dropped_link_counts_down_and_ends_after_five_minutes() {
    let (a, _b, mut shown) = alone().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.drop_out(ID))));
    let countdown = |shown: &mut tokio::sync::mpsc::Receiver<tokio_tungstenite::tungstenite::Message>| {
        std::iter::from_fn(|| shown.try_recv().ok()).any(|frame| String::from_utf8_lossy(&frame.into_data()).contains("countdown"))
    };
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!countdown(&mut shown), "uma falha curta não mostra a contagem");
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(countdown(&mut shown));
    assert_eq!(projected(&a).await, 1);
    tokio::time::sleep(Duration::from_secs(300)).await;
    assert_eq!(projected(&a).await, 0);
}

#[tokio::test(start_paused = true)]
async fn leaving_by_escape_releases_the_key_and_stops_the_picture_over_there() {
    let (a, mut b, _shown) = alone().await;
    b.change(|node| node.screen = true);
    settle().await;
    let request = br#"{"width":1920,"height":1080,"fps":60}"#.to_vec();
    let _ = a.events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind: VIEW, data: request }));
    settle().await;
    b.did();
    key(&a, 1);
    settle().await;
    assert!(look(&b, |hub| hub.peers[ID].showing.is_some()).await, "o outro está a mandar a imagem");
    assert_eq!(b.did().len(), 1, "a tecla chegou premida");
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(projected(&a).await, 0);
    assert!(!b.did().is_empty(), "a tecla largou-se");
    assert!(look(&b, |hub| hub.peers[ID].held.is_empty() && hub.peers[ID].showing.is_none()).await);
}

#[tokio::test(start_paused = true)]
async fn the_only_screen_covered_has_no_edge_to_leave_by() {
    let (a, _b, _shown) = alone().await;
    assert!(neighbours(&a).await.is_empty());
    a.input(Input::Activated { side: Side::Right, x: 1999.0, y: 500.0 });
    settle().await;
    assert!(!look(&a, |hub| hub.pilot.driving()).await);
    let _ = a.events.send(Event::Ask(Ask::Unmirror));
    settle().await;
    assert_eq!(neighbours(&a).await, vec![(Side::Right, ID.into())]);
}

#[tokio::test(start_paused = true)]
async fn stopping_from_the_shown_side_ends_only_the_projection() {
    let (a, mut b, mut shown) = alone().await;
    b.change(|node| node.screen = true);
    settle().await;
    let data = br#"{"width":1920,"height":1080,"fps":60}"#.to_vec();
    let _ = a.events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind: VIEW, data }));
    key(&a, 1);
    settle().await;
    assert!(look(&b, |hub| hub.peers[ID].usage.shown_projected).await, "quem mostra sabe que é uma projeção");
    b.did();
    // O canal de ensaio só guarda oito mensagens: esvazia-se antes.
    while shown.try_recv().is_ok() {}
    let _ = b.events.send(Event::Ask(Ask::StopProjected { node: ID.into() }));
    settle().await;
    let closes = std::iter::from_fn(|| shown.try_recv().ok()).any(|frame| String::from_utf8_lossy(&frame.into_data()).contains(r#""close":true"#));
    assert!(closes, "a janela do outro recebe ordem de fecho");
    // O que a janela faz ao recebê-la.
    let _ = a.events.send(Event::Viewer(viewer::Event::Closed { node: ID.into(), window: 1 }));
    settle().await;
    assert_eq!(projected(&a).await, 0);
    assert!(!b.did().is_empty(), "a tecla largou-se");
    assert!(look(&b, |hub| hub.peers[ID].held.is_empty() && hub.peers[ID].showing.is_none()).await);
    assert!(look(&b, |hub| hub.peers[ID].node.screen).await && look(&a, |hub| hub.peers[ID].node.screen).await, "o acordo fica");
}

/// O pedido de um par `v1.0.1.0`, sem `projected`.
#[test]
fn an_older_peer_ignores_the_projection_mark() {
    #[derive(serde::Deserialize)]
    struct Older {
        width: u32,
        fps: u32,
    }
    let marked = ViewRequest { width: 1920, fps: 60, projected: true, ..ViewRequest::default() };
    let read: Older = serde_json::from_slice(&encode(&marked)).unwrap();
    assert_eq!((read.width, read.fps), (1920, 60));
    let plain = ViewRequest { projected: false, ..marked };
    assert!(!String::from_utf8(encode(&plain)).unwrap().contains("projected"), "sem projeção o pedido é o de sempre");
}
