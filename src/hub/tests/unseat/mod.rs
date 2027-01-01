//! Retirar a célula de um nó tem de acabar com tudo o que este computador fazia com ele.
use tokio::sync::mpsc::Receiver;
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::ipc::Ask;
use crate::screen::viewer::{self, Screen};
use crate::wire::frames::VIEW;

const WINDOW: u64 = 7;
const EXTEND: &[u8] = br#"{"width":1280,"height":720,"fps":30,"extend":true}"#;

async fn look<T: Send + 'static>(on: &Computer, read: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = on.events.send(Event::Look(Box::new(move |hub| drop(tell.send(read(hub))))));
    told.await.unwrap()
}

/// (mostra-se como monitor, janela «Ver ecrã», monitor a repor, janela a repor)
async fn state(on: &Computer) -> (bool, bool, bool, bool) {
    look(on, |hub| {
        let peer = &hub.peers[ID];
        let open = hub.restore.open(ID);
        (peer.showing.is_some(), peer.window.is_some(), open.monitor, open.view)
    })
    .await
}

fn extend(on: &Computer) {
    let _ = on.events.send(Event::Frame { node: ID.into(), kind: VIEW, data: EXTEND.to_vec() });
}

/// `a` com o monitor extra em `b` e a janela do ecrã dele aberta, nas duas células.
async fn busy() -> (Computer, Computer, Receiver<Message>) {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.change(|node| {
        (node.screen, node.display, node.x) = (true, "send".into(), 1);
        (node.monitor_side, node.monitor_x) = ("right".into(), 1);
    });
    let _ = a.events.send(Event::Ask(Ask::Extend { node: ID.into() }));
    extend(&a);
    let (screen, shown) = Screen::blank();
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.show(ID))));
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: WINDOW, screen }));
    settle().await;
    assert_eq!(state(&a).await, (true, true, true, true));
    a.grabbed();
    b.did();
    (a, b, shown)
}

fn no_control_cell(node: &mut Node) {
    (node.x, node.side, node.enabled) = (0, String::new(), false);
}

fn no_display_cell(node: &mut Node) {
    (node.monitor_x, node.monitor_side) = (0, String::new());
}

/// A janela fecha quando quem lhe envia a larga.
fn closed(shown: &mut Receiver<Message>) -> bool {
    loop {
        match shown.try_recv() {
            Ok(_) => continue,
            Err(problem) => return problem == tokio::sync::mpsc::error::TryRecvError::Disconnected,
        }
    }
}

#[tokio::test(start_paused = true)]
#[cfg_attr(not(target_os = "linux"), ignore = "só o Linux cria o monitor extra")]
async fn a_node_without_a_cell_keeps_nothing_open() {
    let (mut a, mut b, mut shown) = busy().await;
    a.change(|node| (node.monitor_side, node.monitor_x) = ("right".into(), 2));
    settle().await;
    assert_eq!(state(&a).await, (true, true, true, true), "mudar de célula não é retirar");
    a.change(|node| {
        no_control_cell(node);
        no_display_cell(node);
    });
    settle().await;
    assert_eq!(state(&a).await, (false, false, false, false));
    assert!(closed(&mut shown), "a janela «Ver ecrã» fecha");
    // A imagem que ainda pede não volta a abrir o monitor.
    extend(&a);
    settle().await;
    assert!(!state(&a).await.0);
    // E o rato não passa para lá pela borda.
    b.did();
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(30, true));
    settle().await;
    assert_eq!(b.did(), []);
}

#[tokio::test(start_paused = true)]
async fn removing_the_cell_while_driving_gives_the_mouse_back() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(30, true));
    settle().await;
    a.grabbed();
    b.did();
    a.change(no_control_cell);
    settle().await;
    assert!(matches!(a.grabbed().first(), Some(Grab::Release(_))));
    assert_eq!(b.did(), [Act::Key(30, false)]);
}

/// «Trocar» de controlar para estender, e ao contrário: só sai o que era da célula retirada.
#[tokio::test(start_paused = true)]
#[cfg_attr(not(target_os = "linux"), ignore = "só o Linux cria o monitor extra")]
async fn each_kind_of_cell_takes_only_its_own() {
    let (mut a, _b, mut shown) = busy().await;
    a.change(no_control_cell);
    settle().await;
    assert_eq!(state(&a).await, (true, false, true, false), "o monitor extra fica");
    assert!(closed(&mut shown));

    let (mut a, _b, mut shown) = busy().await;
    a.change(no_display_cell);
    settle().await;
    assert_eq!(state(&a).await, (false, true, false, true), "a janela do ecrã fica");
    assert!(!closed(&mut shown));
    extend(&a);
    settle().await;
    assert!(!state(&a).await.0, "não se reabre sozinho");
    // Um clique de propósito volta a valer.
    let _ = a.events.send(Event::Ask(Ask::Extend { node: ID.into() }));
    extend(&a);
    settle().await;
    assert!(state(&a).await.0);
}

#[test]
fn an_ended_session_is_not_a_removed_cell() {
    let had = Node { mode: "send".into(), side: "right".into(), display: "send".into(), monitor_side: "left".into(), ..Node::default() };
    assert_eq!(had.lost_cells(&had), (false, false));
    assert_eq!(had.lost_cells(&Node::default()), (false, false));
}
