//! Uma janela do portátil largada no HDMI: a projetar um nó, entra nele; sem projeção, é só do sistema.
use super::*;
use crate::appwindow::system::Moved;
use crate::hub::appwindow::{NOT_AGREED, SEEN_THERE};
use crate::screen::viewer;
use crate::wire::frames::VIEW;
use crate::wire::messages::{ViewRequest, encode};

const WINDOW: isize = 7;
const ON_HDMI: (f64, f64) = (2500.0, 500.0);
const ON_LAPTOP: (f64, f64) = (900.0, 500.0);

/// `a` com o portátil e o HDMI, este a projetar `b`; `back`: o acordo deixa `b` controlar `a`.
async fn projecting(back: bool) -> (Computer, Computer) {
    let (mut a, mut b) = pair(if back { ("both", "both") } else { ("send", "receive") }).await;
    a.change(|node| node.screen = true);
    b.change(|node| node.screen = true);
    monitors(&a, &["eDP-1", "HDMI-1"]);
    settle().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "HDMI-1"))));
    let (screen, shown) = viewer::Screen::blank();
    // A janela da projeção fica aberta até ao fim do ensaio.
    std::mem::forget(shown);
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    (a, b)
}

/// Larga a janela; devolve se ela apareceu em `b` e o aviso que ficou em `a`.
async fn land(a: &Computer, b: &Computer, at: (f64, f64), injected: bool) -> (bool, &'static str) {
    let _ = a.events.send(Event::Window(Moved::Started { injected }));
    let _ = a.events.send(Event::Window(Moved::Landed { window: WINDOW, at, injected }));
    settle().await;
    (look(b, |hub| hub.peers[ID].frameless).await, look(a, |hub| hub.window_notice()).await)
}

#[tokio::test(start_paused = true)]
async fn on_the_monitor_that_shows_a_node_the_window_goes_into_it() {
    let (a, b) = projecting(true).await;
    assert_eq!(land(&a, &b, ON_HDMI, false).await, (true, ""));
}

#[tokio::test(start_paused = true)]
async fn on_a_monitor_of_this_computer_nothing_happens() {
    let (a, b) = projecting(true).await;
    assert_eq!(land(&a, &b, ON_LAPTOP, false).await, (false, ""));
    // O mesmo HDMI, depois de parar a projeção.
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.unproject_monitor("HDMI-1"))));
    settle().await;
    assert_eq!(land(&a, &b, ON_HDMI, false).await, (false, ""));
}

#[tokio::test(start_paused = true)]
async fn without_the_agreement_it_stays_and_says_why() {
    let (a, b) = projecting(false).await;
    assert_eq!(land(&a, &b, ON_HDMI, false).await, (false, NOT_AGREED));
}

#[tokio::test(start_paused = true)]
async fn a_drag_made_from_afar_does_not_send_it() {
    let (a, b) = projecting(true).await;
    assert_eq!(land(&a, &b, ON_HDMI, true).await, (false, ""));
}

#[tokio::test(start_paused = true)]
async fn a_node_that_already_sees_this_screen_does_not_get_it() {
    let (a, b) = projecting(true).await;
    let (screen, shown) = viewer::Screen::blank();
    std::mem::forget(shown);
    let _ = b.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 2, screen }));
    let data = encode(&ViewRequest { width: 800, fps: 60, ..ViewRequest::default() });
    let _ = b.events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind: VIEW, data }));
    settle().await;
    assert_eq!(land(&a, &b, ON_HDMI, false).await, (false, SEEN_THERE));
}
