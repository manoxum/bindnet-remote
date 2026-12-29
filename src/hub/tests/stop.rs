use super::*;
use crate::screen::viewer::{self, Screen};
use crate::wire::frames::KEY;

#[tokio::test(start_paused = true)]
async fn stopping_control_also_stops_the_open_window() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    settle().await;
    let (screen, _shown) = Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    settle().await;
    let events = a.events.clone();
    let typed = |down| events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind: KEY, data: vec![0, 30, down] })).ok().unwrap();
    typed(1);
    settle().await;
    assert_eq!(b.did(), [Act::Key(30, true)]);
    a.change(|node| node.enabled = false);
    settle().await;
    assert_eq!(b.did(), [Act::Key(30, false)], "o que a janela premiu larga-se");
    typed(1);
    settle().await;
    assert_eq!(b.did(), []);
    a.change(|node| node.enabled = true);
    settle().await;
    typed(1);
    settle().await;
    assert_eq!(b.did(), [Act::Key(30, true)]);
}
