//! Arrastar uma janela do computador controlado (`b`) para quem o controla (`a`).
use tokio::sync::mpsc::Receiver;
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::screen::viewer::{Event as Viewed, Screen};
use crate::wire::frames::{BUTTON, KEY, POINTER, VIEW, VIEW_INFO, code};
use crate::wire::messages::{ViewRequest, encode};

mod icon;
mod moving;
mod refusals;
mod remote;
mod scroll;
mod skeleton;
mod unmirror;

const WINDOW: isize = 7;

/// `a` controla `b` e já lá entrou: a borda por onde se entra em `b` é a esquerda.
async fn entered() -> (Computer, Computer) {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.change(|node| node.screen = true);
    b.change(|node| node.screen = true);
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    b.did();
    (a, b)
}

fn drop_window(b: &Computer, side: Side) {
    let _ = b.events.send(Event::Look(Box::new(move |hub| hub.window_dropped(WINDOW, &[side], false))));
}

async fn look<T: Send + 'static>(computer: &Computer, see: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| {
        let _ = tell.send(see(hub));
    })));
    told.await.unwrap()
}

/// O visor que `a` abriu, como se o navegador se tivesse ligado, e o pedido de imagem dele.
async fn viewer(a: &Computer) -> Receiver<Message> {
    let (screen, shown) = Screen::blank();
    let _ = a.events.send(Event::Viewer(Viewed::Opened { node: ID.into(), window: 1, screen }));
    from_viewer(a, VIEW, encode(&ViewRequest { width: 800, fps: 60, ..ViewRequest::default() }));
    settle().await;
    shown
}

fn from_viewer(a: &Computer, kind: u8, data: Vec<u8>) {
    let _ = a.events.send(Event::Viewer(Viewed::Frame { node: ID.into(), kind, data }));
}

fn infos(shown: &mut Receiver<Message>) -> Vec<String> {
    let messages = std::iter::from_fn(|| shown.try_recv().ok()).map(|message| message.into_data());
    messages.filter(|data| data.first() == Some(&VIEW_INFO)).map(|data| String::from_utf8_lossy(&data[1..]).into_owned()).collect()
}

#[tokio::test(start_paused = true)]
async fn the_window_goes_shows_frameless_and_takes_gestures() {
    let (a, mut b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    assert!(look(&a, |hub| hub.peers[ID].frameless).await);
    let mut shown = viewer(&a).await;
    assert!(infos(&mut shown).iter().any(|info| info.contains("frameless")));
    assert!(look(&b, |hub| hub.peers[ID].windowed && hub.peers[ID].showing.is_some()).await);
    b.did();
    from_viewer(&a, POINTER, vec![0, 1, 0, 1]);
    from_viewer(&a, BUTTON, code(272, true));
    from_viewer(&a, KEY, code(30, true));
    settle().await;
    // O apontar faz-se na janela; o resto vai pelo caminho de sempre.
    assert_eq!(b.did(), [Act::Button(272, true), Act::Key(30, true)]);
    // Fechar o visor termina e larga tudo.
    let _ = a.events.send(Event::Viewer(Viewed::Closed { node: ID.into(), window: 1 }));
    settle().await;
    let did = b.did();
    assert!(did.contains(&Act::Button(272, false)) && did.contains(&Act::Key(30, false)), "{did:?}");
    assert!(look(&b, |hub| !hub.peers[ID].windowed && hub.peers[ID].showing.is_none()).await);
}

#[tokio::test(start_paused = true)]
async fn a_lost_window_never_turns_into_the_whole_screen() {
    let (a, mut b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let mut shown = viewer(&a).await;
    infos(&mut shown);
    let _ = b.events.send(Event::Look(Box::new(|hub| hub.window_lost(WINDOW))));
    settle().await;
    assert!(infos(&mut shown).iter().any(|info| info.contains("close")));
    b.did();
    from_viewer(&a, POINTER, vec![0, 1, 0, 1]);
    from_viewer(&a, BUTTON, code(272, true));
    from_viewer(&a, VIEW, encode(&ViewRequest { width: 800, fps: 60, ..ViewRequest::default() }));
    settle().await;
    assert_eq!(b.did(), []);
    assert!(look(&b, |hub| hub.peers[ID].showing.is_none()).await, "o ecrã inteiro não se mostra no lugar dela");
}
