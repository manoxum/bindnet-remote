use super::*;

const T: u64 = 10_000_000;

fn node(authorized_at: u64) -> Node {
    let session = Some(SessionRule { resume_minutes: 2, reask_hours: 0, authorized_at });
    Node { id: "n".into(), mode: "both".into(), display: "both".into(), clipboard: true, session, ..Node::default() }
}

fn apply(locks: &mut Locks, authorized_at: u64, wall: u64) -> (bool, Node) {
    let mut nodes = [node(authorized_at)];
    locks.restrict(&mut nodes, wall);
    (locks.locked("n"), nodes[0].clone())
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn locked_keeps_only_what_i_do_there() {
    let mut locks = Locks::new(T);
    let (locked, left) = apply(&mut locks, 0, T);
    assert!(locked && left.mode == "send" && left.display.is_empty() && !left.clipboard);
    assert_eq!(locks.code("n").len(), 32);
    let (locked, left) = apply(&mut locks, T, T);
    assert!(!locked && left.mode == "both" && left.clipboard && locks.code("n").is_empty());
}

#[test]
fn a_short_drop_resumes_and_a_long_one_asks() {
    let mut locks = Locks::new(T);
    apply(&mut locks, T, T);
    assert!(!locks.present("n", "a", secs(100), T));
    locks.lost("n");
    assert!(locks.held("n"), "até dizer quem é, nada passa");
    assert!(!locks.present("n", "a", secs(200), T) && !locks.held("n"));
    locks.lost("n");
    assert!(locks.present("n", "a", secs(400), T), "passou dos dois minutos");
    assert!(apply(&mut locks, T, T).0);
    assert!(!apply(&mut locks, T + 1, T).0, "uma autorização nova abre");
}

#[test]
fn a_new_asker_a_suspension_or_a_restart_asks() {
    let mut locks = Locks::new(T);
    apply(&mut locks, T, T);
    locks.present("n", "a", secs(100), T);
    assert!(locks.present("n", "b", secs(101), T), "outro arranque de quem pede");
    let mut locks = Locks::new(T);
    apply(&mut locks, T, T);
    locks.present("n", "a", secs(100), T);
    assert!(!locks.present("n", "a", secs(105), T));
    assert!(locks.present("n", "a", secs(1000), T), "suspenso sem o canal cair");
    assert!(apply(&mut Locks::new(T + BEFORE_START + 1), T, T + 60_000).0, "os serviços pararam");
}

#[test]
fn hours_cut_while_connected() {
    let mut locks = Locks::new(T);
    let mut nodes = [node(T)];
    nodes[0].session = Some(SessionRule { resume_minutes: 2, reask_hours: 1, authorized_at: T });
    locks.restrict(&mut nodes.clone(), T);
    assert!(!locks.overdue(T + 3_599_000));
    assert!(locks.overdue(T + 3_600_000));
}

#[test]
fn one_proof_at_a_time_for_the_right_entry() {
    let mut locks = Locks::new(T);
    apply(&mut locks, 0, T);
    let code = locks.code("n").to_string();
    assert!(!locks.takes_proof("n", "outra", secs(1)));
    assert!(locks.takes_proof("n", &code, secs(1)));
    assert!(!locks.takes_proof("n", &code, secs(1)));
    assert!(locks.takes_proof("n", &code, secs(2)));
}

#[test]
fn off_or_only_me_over_there_never_locks() {
    let mut locks = Locks::new(T);
    let mut nodes = [Node { session: None, ..node(0) }, Node { id: "m".into(), mode: "send".into(), display: String::new(), ..node(0) }];
    assert!(locks.restrict(&mut nodes, T).is_empty());
    assert!(!locks.held("n") && !locks.held("m"));
}
