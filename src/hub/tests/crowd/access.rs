//! Quem pode, quantos cabem e o que acontece quando deixam de poder.
use super::*;

#[tokio::test(start_paused = true)]
async fn a_lost_connection_lets_go_and_leaves_the_other_alone() {
    let mut host = computer(2, 0).await;
    let (mut a, mut b) = (Visitor::new(&host, 1, true).await, Visitor::new(&host, 2, true).await);
    b.point(9, 9).await;
    a.point(9, 9).await;
    a.send(BUTTON, &code(LEFT, true)).await;
    settle().await;
    host.did();
    b.all();
    drop(a);
    settle().await;
    assert_eq!(host.did(), [Act::Button(LEFT, false)]);
    let list = crowd(&b.all()).unwrap();
    assert!(!list.shared && list.people.len() == 1);
    b.point(65535, 65535).await;
    assert_eq!(host.did(), [Act::Point(1.0, 1.0)], "outra vez sozinho, tudo como antes");
}

#[tokio::test(start_paused = true)]
async fn the_limit_holds_and_does_not_throw_anyone_out() {
    let mut host = computer(3, 2).await;
    let (mut a, _b) = (Visitor::new(&host, 1, true).await, Visitor::new(&host, 2, true).await);
    let mut c = Visitor::new(&host, 3, true).await;
    assert!(problem(&c.all()).contains("2 pessoas"));
    c.click().await;
    assert_eq!(host.did(), []);
    allow(&host, (1..=3).map(guest).collect(), 1);
    a.click().await;
    assert_eq!(host.did().len(), 2, "quem já cá estava continua");
}

#[tokio::test(start_paused = true)]
async fn one_can_be_left_only_watching() {
    let mut host = computer(2, 0).await;
    let (mut a, mut b) = (Visitor::new(&host, 1, true).await, Visitor::new(&host, 2, true).await);
    a.point(5, 5).await;
    a.send(BUTTON, &code(LEFT, true)).await;
    settle().await;
    host.did();
    allow(&host, vec![Node { view_only: true, ..guest(1) }, guest(2)], 0);
    settle().await;
    assert_eq!(host.did(), [Act::Button(LEFT, false)], "o que tinha premido larga-se já");
    a.all();
    a.point(7, 7).await;
    assert_eq!(crowd(&a.all()), None, "passar por cima não é tentar mexer");
    a.send(KEY, &code(30, true)).await;
    a.click().await;
    let told = crowd(&a.all()).unwrap();
    assert!(told.refused.contains("ver") && told.people.iter().any(|one| one.id == told.me && !one.controls));
    b.click().await;
    assert_eq!(host.did().len(), 2, "o outro nem deu por isso");
}

#[tokio::test(start_paused = true)]
async fn an_agreement_gives_nothing_to_another() {
    let mut host = computer(1, 0).await;
    let mut a = Visitor::new(&host, 1, true).await;
    let mut stranger = Visitor::new(&host, 2, true).await;
    stranger.click().await;
    a.click().await;
    assert_eq!(host.did().len(), 2, "só os de quem tem acordo");
    assert!(stranger.all().iter().all(|one| one.0 != CROWD));
}

#[tokio::test(start_paused = true)]
async fn a_revoked_agreement_lets_go_and_hears_nothing_more() {
    let mut host = computer(2, 0).await;
    let (mut a, mut b) = (Visitor::new(&host, 1, true).await, Visitor::new(&host, 2, true).await);
    b.point(9, 9).await;
    a.point(9, 9).await;
    a.send(BUTTON, &code(LEFT, true)).await;
    settle().await;
    host.did();
    allow(&host, vec![guest(2)], 0);
    settle().await;
    assert_eq!(host.did(), [Act::Button(LEFT, false)]);
    a.all();
    a.send(BUTTON, &code(LEFT, true)).await;
    b.point(65535, 65535).await;
    assert_eq!(host.did(), [Act::Point(1.0, 1.0)], "o outro fica sozinho e como antes");
    assert!(a.all().iter().all(|one| one.0 != CROWD && one.0 != CURSORS));
}
