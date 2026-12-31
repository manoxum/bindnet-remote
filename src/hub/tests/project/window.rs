//! A projeção cuja janela não chega a servir: o monitor volta a ser deste computador.
use std::time::Duration;

use super::*;
use crate::screen::viewer;

/// `a` com um só ecrã, com a projeção de `b` pedida e a janela ainda por abrir.
async fn asked() -> (Computer, Computer) {
    let (mut a, b) = pair(("send", "receive")).await;
    a.change(|node| node.screen = true);
    monitors(&a, &["eDP-1"]);
    settle().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "eDP-1"))));
    settle().await;
    assert_eq!(state(&a).await, (1, true));
    (a, b)
}

/// Quantos monitores estão projetados, e se as bordas estão fechadas por isso.
async fn state(a: &Computer) -> (usize, bool) {
    look(a, |hub| (hub.projected.len(), hub.pilot.covered)).await
}

#[tokio::test(start_paused = true)]
async fn a_link_dropped_before_the_window_opens_gives_the_monitor_back() {
    let (a, _b) = asked().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.peers[ID].links.close())));
    settle().await;
    let (screen, mut shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    assert_eq!(state(&a).await, (0, false));
    let closes = std::iter::from_fn(|| shown.try_recv().ok()).any(|frame| String::from_utf8_lossy(&frame.into_data()).contains(r#""close":true"#));
    assert!(closes, "a janela não fica a tapar o único ecrã");
    assert!(!look(&a, |hub| hub.peers[ID].viewer_cancelled).await, "a janela seguinte abre normalmente");
}

#[tokio::test(start_paused = true)]
async fn a_window_that_never_opens_gives_the_monitor_back() {
    let (a, _b) = asked().await;
    tokio::time::sleep(Duration::from_secs(25)).await;
    assert_eq!(state(&a).await, (1, true), "um arranque lento ainda cabe");
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(state(&a).await, (0, false));
    // Chegando tarde, fecha-se.
    let (screen, mut shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    assert!(String::from_utf8_lossy(&shown.try_recv().unwrap().into_data()).contains(r#""close":true"#));
}
