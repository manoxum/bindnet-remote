//! Estado da janela do monitor extra pedido por quem estende.
use std::time::Duration;

use tokio::sync::mpsc::Receiver;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;

use super::super::{Computer, ID, pair, settle};
use crate::hub::Event;
use crate::ipc::Ask;
use crate::screen::viewer::{self, Screen, WINDOW_STATE};

async fn titled(shown: &mut Receiver<Message>) -> bool {
    let found = async {
        loop {
            if shown.recv().await.unwrap().into_data().first() == Some(&WINDOW_STATE) {
                return;
            }
        }
    };
    timeout(Duration::from_millis(300), found).await.is_ok()
}

fn ask(computer: &Computer, state: &str) {
    let _ = computer.events.send(Event::Ask(Ask::WindowState { node: ID.into(), state: state.into() }));
}

#[tokio::test]
async fn only_the_extra_monitor_window_changes_and_not_too_often() {
    let (a, b) = pair(("send", "receive")).await;
    settle().await;
    let _ = a.events.send(Event::Ask(Ask::Extend { node: ID.into() }));
    settle().await;
    let (screen, mut shown) = Screen::blank();
    let _ = b.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    ask(&a, "outra coisa");
    assert!(!titled(&mut shown).await);
    ask(&a, "maximize");
    assert!(titled(&mut shown).await);
    ask(&a, "restore");
    assert!(!titled(&mut shown).await, "um por segundo");
    // Uma janela que não é o monitor extra não se mexe.
    sleep(Duration::from_secs(1)).await;
    let _ = b.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().unseated.guest_window = false)));
    ask(&a, "fullscreen");
    assert!(!titled(&mut shown).await);
}
