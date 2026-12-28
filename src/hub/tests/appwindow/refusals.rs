//! Quem não recebe uma janela, e o que a revogação desfaz.
use super::*;
use crate::appwindow::system::RESIZED;
use crate::wire::frames::WINDOW_RESIZE;

#[tokio::test(start_paused = true)]
async fn an_old_node_or_another_border_gets_nothing() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Right);
    settle().await;
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await, "por aquela borda não se chega a ele");
    let _ = b.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.windows = false)));
    drop_window(&b, Side::Left);
    settle().await;
    assert!(!look(&a, |hub| hub.peers[ID].frameless).await, "quem não disse que sabe não recebe");
}

#[tokio::test(start_paused = true)]
async fn revoking_control_closes_the_window_at_once() {
    let (a, mut b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let mut shown = viewer(&a).await;
    from_viewer(&a, POINTER, vec![0, 1, 0, 1]);
    from_viewer(&a, KEY, code(30, true));
    settle().await;
    b.did();
    infos(&mut shown);
    b.change(|node| node.view_only = true);
    settle().await;
    assert!(infos(&mut shown).iter().any(|info| info.contains("close")));
    assert!(b.did().contains(&Act::Key(30, false)));
    from_viewer(&a, KEY, code(31, true));
    settle().await;
    assert_eq!(b.did(), []);
    assert!(look(&b, |hub| !hub.peers[ID].windowed).await);
}

#[tokio::test(start_paused = true)]
async fn resizing_the_viewer_resizes_the_window_only_while_it_may() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let _shown = viewer(&a).await;
    let asked = || RESIZED.with_borrow(Vec::clone);
    from_viewer(&a, WINDOW_RESIZE, vec![3, 32, 2, 88]);
    settle().await;
    assert_eq!(asked(), [(800, 600)]);
    // Uma origem que não o anuncia não recebe a moldura.
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.window_resizes = false)));
    from_viewer(&a, WINDOW_RESIZE, vec![1, 0, 1, 0]);
    settle().await;
    assert_eq!(asked(), [(800, 600)]);
}
