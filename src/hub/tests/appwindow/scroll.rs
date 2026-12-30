use super::*;
use crate::wire::frames::{SCROLL, scroll};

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
    // Cada roda volta primeiro ao sítio apontado: o ponteiro da origem pode já ter saído dele.
    let at = (1.0 / 65535.0, 1.0 / 65535.0);
    assert_eq!(crate::appwindow::system::POINTED.take(), [at, at, at]);
}
