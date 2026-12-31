//! Nada fica preso de um pedido, de uma janela ou de um nó para o seguinte.
use super::*;
use crate::hub::clipboard::News;
use crate::hub::clipboard::chain::PATIENCE;

async fn owed(b: &Computer) -> Vec<String> {
    let (tell, told) = tokio::sync::oneshot::channel();
    look(b, move |hub| drop(tell.send(hub.peers[FAR].clip.relay.owed.clone())));
    told.await.unwrap()
}

fn viewer_says(b: &Computer, event: viewer::Event) {
    let _ = b.events.send(Event::Viewer(event));
}

#[tokio::test]
async fn an_old_timer_does_not_answer_a_newer_request() {
    let tree = Tree::new("temporizador");
    let (_a, b, _c) = chain(&tree.0).await;
    COPIED.set(String::new());
    leave(&b).await;
    look(&b, |hub| hub.frame(FAR, CLIPBOARD, b"um".to_vec()));
    sleep(PATIENCE / 2).await;
    COPIED.set("dois".into());
    leave(&b).await;
    // Passa o prazo do primeiro pedido, não o do segundo.
    sleep(PATIENCE / 2 + Duration::from_millis(50)).await;
    assert_ne!(text_to(&b, ID).await, "dois");
    sleep(PATIENCE).await;
    assert_eq!(text_to(&b, ID).await, "dois");
}

#[tokio::test]
async fn a_node_closed_by_pin_gets_nothing() {
    let tree = Tree::new("pin");
    let (_a, b, _c) = chain(&tree.0).await;
    look(&b, |hub| hub.peers.get_mut(FAR).unwrap().barred = true);
    COPIED.set("segredo".into());
    window(&b, CLIPBOARD);
    leave(&b).await;
    assert_eq!(text_to(&b, ID).await, "segredo", "responde-se logo, sem esperar por ele");
    look(&b, |hub| hub.frame(ID, CLIPBOARD, b"de a".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, FAR).await, "");
    // Aberto outra vez, a janela só volta a contar quando disser que tem o foco.
    look(&b, |hub| hub.peers.get_mut(FAR).unwrap().barred = false);
    look(&b, |hub| hub.frame(ID, CLIPBOARD, b"outro".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, FAR).await, "");
}

#[tokio::test]
async fn a_new_window_does_not_inherit_the_focus_nor_who_waits() {
    let tree = Tree::new("janela-nova");
    let (_a, b, _c) = chain(&tree.0).await;
    COPIED.set(String::new());
    leave(&b).await;
    assert_eq!(owed(&b).await, [ID]);
    // Sem passar pelo «fechada», como quando o acordo ou a grelha a retiram.
    look(&b, |hub| hub.peers.get_mut(FAR).unwrap().window = None);
    let (screen, shown) = viewer::Screen::blank();
    std::mem::forget(shown);
    viewer_says(&b, viewer::Event::Opened { node: FAR.into(), window: 2, screen });
    look(&b, |hub| hub.frame(ID, CLIPBOARD, b"de a".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, FAR).await, "");
    look(&b, |hub| hub.clip_news(FAR, News::Written));
    settle().await;
    assert!(owed(&b).await.is_empty());
}

#[tokio::test]
async fn losing_who_asked_or_waiting_too_long_clears_it() {
    let tree = Tree::new("preso");
    let (_a, b, _c) = chain(&tree.0).await;
    COPIED.set(String::new());
    leave(&b).await;
    look(&b, |hub| hub.lose(ID));
    assert!(owed(&b).await.is_empty());

    look(&b, |hub| {
        let relay = &mut hub.peers.get_mut(FAR).unwrap().clip.relay;
        relay.owed = vec![ID.into()];
        relay.since = tokio::time::Instant::now().checked_sub(Duration::from_secs(31));
        hub.clip_news(FAR, News::Overdue);
    });
    assert!(owed(&b).await.is_empty());
}
