//! «Desfazer espelho», dos dois lados, e a janela que volta sozinha quando o destino não a mostra.
use super::*;
use crate::ipc::Ask;

async fn shared(b: &Computer) -> bool {
    look(b, |hub| hub.peers[ID].windowed || hub.peers[ID].showing.is_some()).await
}

/// Sem janela solta, o mesmo gesto pode voltar a ser feito.
async fn free(b: &Computer) -> bool {
    look(b, |hub| hub.gate_is_free(ID)).await
}

#[tokio::test(start_paused = true)]
async fn the_origin_takes_its_window_back() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let mut screen = viewer(&a).await;
    infos(&mut screen);
    assert!(shared(&b).await);
    let _ = b.events.send(Event::Ask(Ask::Unmirror));
    settle().await;
    assert!(infos(&mut screen).iter().any(|info| info.contains("close")), "o visor do outro fecha");
    assert!(!shared(&b).await);
}

#[tokio::test(start_paused = true)]
async fn the_viewer_side_gives_the_window_back() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let _screen = viewer(&a).await;
    let _ = a.events.send(Event::Ask(Ask::Unmirror));
    settle().await;
    assert!(look(&a, |hub| !hub.peers[ID].frameless && hub.peers[ID].window.is_none()).await);
    assert!(!shared(&b).await);
    assert!(free(&b).await);
}

#[tokio::test(start_paused = true)]
async fn a_refusal_gives_the_window_back_at_once() {
    let (mut a, b) = entered().await;
    a.change(|node| node.screen = false);
    settle().await;
    drop_window(&b, Side::Left);
    settle().await;
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await);
    assert!(free(&b).await, "não fica escondida à espera do prazo");
}

#[tokio::test(start_paused = true)]
async fn undoing_before_the_viewer_opens_never_shows_the_screen() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let _ = a.events.send(Event::Ask(Ask::Unmirror));
    settle().await;
    let mut screen = viewer(&a).await;
    assert!(infos(&mut screen).iter().any(|info| info.contains("close")), "o visor atrasado fecha-se");
    assert!(look(&a, |hub| hub.peers[ID].window.is_none()).await);
    assert!(!shared(&b).await, "o pedido de imagem dele não mostra o ecrã inteiro");
}
