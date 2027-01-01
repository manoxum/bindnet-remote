//! Uma captura de ecrã feita durante uma sessão segue logo, sem borda nem foco: o sistema só diz
//! que a área de transferência mudou.
use super::pictures::png;
use std::time::Duration;

use super::*;
use crate::clipboard::image::{COPIED_IMAGE, PASTED_IMAGES};
use crate::hub::Hub;
use crate::screen::viewer;
use crate::wire::frames::{CLIPBOARD, CLIPBOARD_REQUEST};

async fn pasted() -> usize {
    for _ in 0..50 {
        sleep(Duration::from_millis(20)).await;
    }
    PASTED_IMAGES.with_borrow(Vec::len)
}

fn copied(on: &Computer) {
    let _ = on.events.send(Event::ClipboardChanged);
}

fn look(computer: &Computer, then: impl FnOnce(&mut Hub) + Send + 'static) {
    let _ = computer.events.send(Event::Look(Box::new(then)));
}

/// O outro é de antes de se receberem todas as cópias: só as capturas de uma sessão lhe seguem.
fn old(computer: &Computer) {
    look(computer, |hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.shares_copies = false);
}

/// `a` com a janela do ecrã de `b` aberta, e `b` a enviar-lhe a imagem.
async fn watching(dir: &Path) -> (Computer, Computer, tokio::sync::mpsc::Receiver<tokio_tungstenite::tungstenite::Message>) {
    let (a, b) = ready(dir, ("send", "receive")).await;
    let (screen, shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    let events = b.events.clone();
    look(&b, move |hub| {
        let task = async move {
            let _keep = events;
            std::future::pending::<()>().await
        };
        hub.peers.get_mut(ID).unwrap().showing = Some(crate::hub::Task::spawn(task));
    });
    focus(&a, CLIPBOARD);
    (old(&a), old(&b));
    settle().await;
    (a, b, shown)
}

/// O que a janela manda ao ganhar (`CLIPBOARD`) e ao perder (`CLIPBOARD_REQUEST`) o foco.
fn focus(computer: &Computer, kind: u8) {
    look(computer, move |hub| hub.peers.get_mut(ID).unwrap().clip.relay.window(kind, Some(1)));
}

#[tokio::test]
async fn a_capture_made_where_the_window_is_reaches_the_origin_once() {
    let tree = Tree::new("captura-aqui");
    let (a, _b, _shown) = watching(&tree.0).await;
    COPIED_IMAGE.set(png(1280, 720));
    copied(&a);
    assert_eq!(pasted().await, 1);
    copied(&a);
    assert_eq!(pasted().await, 1, "a mesma captura não se repete");
}

#[tokio::test]
async fn a_capture_made_on_the_origin_reaches_who_is_watching() {
    let tree = Tree::new("captura-la");
    let (_a, b, _shown) = watching(&tree.0).await;
    COPIED_IMAGE.set(png(1920, 1080));
    // `a` não controla `b` e nada lhe pediu: aceita-a por ter o ecrã dele aberto.
    copied(&b);
    assert_eq!(pasted().await, 1);
}

#[tokio::test]
async fn without_a_screen_session_or_for_text_nothing_is_sent() {
    let tree = Tree::new("captura-fora");
    let (a, b) = ready(&tree.0, ("send", "receive")).await;
    (old(&a), old(&b));
    COPIED_IMAGE.set(png(640, 480));
    copied(&a);
    copied(&b);
    assert_eq!(pasted().await, 0);
    drop((a, b));
    let (a, _b, _shown) = watching(&tree.0).await;
    // Uma cópia com texto (uma folha de cálculo traz os dois) não é uma captura.
    COPIED.set("células".into());
    copied(&a);
    assert_eq!(pasted().await, 0);
}

#[tokio::test]
async fn a_closed_window_takes_no_more_captures() {
    let tree = Tree::new("captura-fechada");
    let (a, b, _shown) = watching(&tree.0).await;
    let _ = a.events.send(Event::Viewer(viewer::Event::Closed { node: ID.into(), window: 1 }));
    settle().await;
    COPIED_IMAGE.set(png(800, 600));
    copied(&b);
    copied(&a);
    assert_eq!(pasted().await, 0);
}

#[tokio::test(start_paused = true)]
async fn a_window_forgotten_in_the_background_takes_no_captures() {
    let tree = Tree::new("captura-ao-fundo");
    let (a, _b, _shown) = watching(&tree.0).await;
    // A ferramenta de captura leva o foco: logo a seguir ainda conta.
    focus(&a, CLIPBOARD_REQUEST);
    COPIED_IMAGE.set(png(1024, 768));
    copied(&a);
    // O relógio parado avança mais depressa do que o disco do outro lado: espera-se pela imagem.
    for _ in 0..3000 {
        if PASTED_IMAGES.with_borrow(|all| !all.is_empty()) {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(pasted().await, 1);
    tokio::time::sleep(Duration::from_secs(120)).await;
    COPIED_IMAGE.set(png(1366, 768));
    copied(&a);
    assert_eq!(pasted().await, 1);
}
