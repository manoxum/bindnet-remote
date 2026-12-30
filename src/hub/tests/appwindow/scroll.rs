use super::*;
use crate::wire::frames::{HELD, SCROLL, codes, scroll};

#[tokio::test(start_paused = true)]
async fn the_wheel_of_the_viewer_reaches_the_window() {
    let (a, mut b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let _shown = viewer(&a).await;
    b.did();
    from_viewer(&a, POINTER, vec![0, 1, 0, 1]);
    from_viewer(&a, SCROLL, scroll(0, 120));
    from_viewer(&a, SCROLL, scroll(-6, -12));
    settle().await;
    assert_eq!(b.did(), [Act::Scroll(0, 120), Act::Scroll(-6, -12)]);
    // Só a roda leva o ponteiro ao sítio do visor; passar por cima não o mexe na origem.
    let at = (1.0 / 65535.0, 1.0 / 65535.0);
    assert_eq!(crate::appwindow::system::POINTED.take(), [at, at]);
}

#[tokio::test(start_paused = true)]
async fn a_held_key_does_not_borrow_the_pointer_of_the_origin() {
    let (a, mut b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let _shown = viewer(&a).await;
    b.did();
    from_viewer(&a, POINTER, vec![0, 1, 0, 1]);
    from_viewer(&a, KEY, code(30, true));
    from_viewer(&a, KEY, code(31, true));
    // A lista do que continua premido aplica-se (larga o 31) sem levar o ponteiro a lado nenhum.
    // O HELD é o canal que o manda, não o visor: entra em `b` como chegado de `a`.
    settle().await;
    let _ = b.events.send(Event::Frame { node: ID.into(), kind: HELD, data: codes([30]) });
    settle().await;
    assert_eq!(b.did(), [Act::Key(30, true), Act::Key(31, true), Act::Key(31, false)]);
    assert!(crate::appwindow::system::POINTED.take().is_empty());
}
