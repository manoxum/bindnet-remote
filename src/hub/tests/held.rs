use super::*;

#[tokio::test(start_paused = true)]
async fn a_key_held_for_long_stays_and_the_mouse_does_not_return() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Key(30, true));
    settle().await;
    b.did();
    a.grabbed();
    sleep(Duration::from_secs(30)).await;
    assert_eq!(b.did(), [], "nem largada nem premida outra vez");
    assert_eq!(a.grabbed(), [], "o rato fica onde estava");
    a.input(Input::Key(30, false));
    settle().await;
    assert_eq!(b.did(), [Act::Key(30, false)]);
}
