use super::*;

#[tokio::test(start_paused = true)]
async fn alone_nothing_changes_and_together_each_has_a_cursor() {
    let mut host = computer(2, 0).await;
    let mut a = Visitor::new(&host, 1, true).await;
    a.point(0, 65535).await;
    a.click().await;
    assert_eq!(host.did(), [Act::Point(0.0, 1.0), Act::Button(LEFT, true), Act::Button(LEFT, false)]);
    let seen = a.all();
    assert!(crowd(&seen).is_some_and(|crowd| !crowd.shared && crowd.people.len() == 1) && places(&seen).is_empty());

    let mut b = Visitor::new(&host, 2, true).await;
    b.point(65535, 0).await;
    assert_eq!(host.did(), [], "o ponteiro verdadeiro fica onde está");
    let (seen, theirs) = (a.all(), b.all());
    let (list, his) = (crowd(&seen).unwrap(), crowd(&theirs).unwrap());
    assert!(list.shared && his.shared && list.me != his.me);
    assert_eq!(list.people.iter().map(|one| &*one.name).collect::<Vec<_>>(), ["Nó 1", "Nó 2"]);
    assert_ne!(list.people[0].color, list.people[1].color);
    assert!(places(&seen).iter().any(|one| one.id == his.me && (one.x, one.y) == (65535, 0)), "{seen:?}");

    sleep(Duration::from_millis(500)).await;
    b.click().await;
    assert_eq!(host.did(), [Act::Point(1.0, 0.0), Act::Button(LEFT, true), Act::Button(LEFT, false)]);
}

#[tokio::test(start_paused = true)]
async fn an_old_node_works_and_hears_nothing_new() {
    let mut host = computer(2, 0).await;
    let (mut old, mut b) = (Visitor::new(&host, 1, false).await, Visitor::new(&host, 2, true).await);
    b.point(9, 9).await;
    host.did();
    sleep(Duration::from_millis(500)).await;
    old.point(65535, 0).await;
    old.click().await;
    assert_eq!(host.did(), [Act::Point(1.0, 0.0), Act::Button(LEFT, true), Act::Button(LEFT, false)]);
    assert!(old.all().iter().all(|one| one.0 != CROWD && one.0 != CURSORS));
    assert_eq!(places(&b.all()).len(), 2, "os outros veem-no");
}

#[tokio::test(start_paused = true)]
async fn the_person_here_comes_first() {
    let mut host = computer(2, 0).await;
    let (mut a, mut b) = (Visitor::new(&host, 1, true).await, Visitor::new(&host, 2, true).await);
    b.point(9, 9).await;
    a.point(9, 9).await;
    a.send(BUTTON, &code(LEFT, true)).await;
    settle().await;
    host.did();
    let _ = host.events.send(Event::Person);
    settle().await;
    assert_eq!(host.did(), [Act::Button(LEFT, false)]);
    assert!(crowd(&a.all()).is_some_and(|list| list.seated));
    b.click().await;
    assert_eq!(host.did(), []);
    sleep(Duration::from_millis(900)).await;
    assert_eq!(host.did().len(), 3, "espera e faz-se quando ela para");
}
