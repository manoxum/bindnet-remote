//! De quem é o ponteiro, e quando passa a outro.
use super::{A, LEFT, Table, two};
use crate::hub::crowd::arbiter::Refusal;
use crate::hub::crowd::waiting::WAITS;
use crate::input::Act::{Button, Key, Motion, Point, Scroll};

#[test]
fn alone_nothing_changes() {
    let mut table = Table::new();
    for act in [Point(0.1, 0.2), Button(LEFT, true), Point(0.3, 0.2), Button(LEFT, false), Motion(1.0, 2.0), Scroll(0, 120), Key(A, true), Key(A, false)] {
        assert_eq!(table.act("a", act.clone()), [act]);
    }
    assert!(!table.0.waiting() && table.refused().is_empty());
}

#[test]
fn moving_only_moves_the_drawn_cursor_and_a_click_brings_the_pointer() {
    let mut table = two();
    assert_eq!(table.act("a", Point(0.2, 0.2)), []);
    assert_eq!(table.act("a", Button(LEFT, true)), [Point(0.2, 0.2), Button(LEFT, true)]);
    // A arrastar, o ponteiro acompanha-o; o outro só mexe o cursor dele.
    assert_eq!(table.act("b", Point(0.8, 0.8)), []);
    assert_eq!(table.act("a", Point(0.3, 0.3)), [Point(0.3, 0.3)]);
    assert_eq!(table.act("a", Button(LEFT, false)), [Button(LEFT, false)]);
    table.pass(500);
    assert_eq!(table.act("b", Scroll(0, 120)), [Point(0.8, 0.8), Scroll(0, 120)]);
}

#[test]
fn a_click_waits_for_a_drag_and_lands_where_it_was_made() {
    let mut table = two();
    table.act("a", Button(LEFT, true));
    assert_eq!(table.act("b", Button(LEFT, true)), []);
    assert_eq!(table.act("b", Button(LEFT, false)), []);
    assert_eq!(table.act("b", Point(0.5, 0.5)), []);
    table.act("a", Button(LEFT, false));
    assert_eq!(table.pass(100), [], "o segundo clique de a ainda pode vir");
    assert_eq!(table.pass(400), [Point(0.9, 0.9), Button(LEFT, true), Button(LEFT, false), Point(0.5, 0.5)]);
    assert!(table.refused().is_empty() && !table.0.waiting());
}

#[test]
fn a_click_that_waited_too_long_is_dropped_whole() {
    let mut table = two();
    table.act("a", Button(LEFT, true));
    table.act("b", Button(LEFT, true));
    assert_eq!(table.pass(WAITS.as_millis() as u64), []);
    assert_eq!(table.refused(), [("b".into(), Refusal::Pointer("a".into()))]);
    // Largar o que não chegou a ser premido não faz nada.
    assert_eq!(table.act("b", Button(LEFT, false)), []);
    assert_eq!(table.act("a", Button(LEFT, false)), [Button(LEFT, false)]);
}

#[test]
fn a_forgotten_drag_gives_way_and_a_lost_one_ends_now() {
    let mut table = two();
    table.act("a", Button(LEFT, true));
    table.pass(10_000);
    assert_eq!(table.act("b", Scroll(0, 120)), [Button(LEFT, false), Point(0.9, 0.9), Scroll(0, 120)]);
    assert_eq!(table.act("a", Button(LEFT, false)), []);
    table.pass(500);
    table.act("a", Button(LEFT, true));
    table.act("b", Button(LEFT, true));
    table.0.leave("a");
    assert_eq!(std::mem::take(&mut table.0.done), [Button(LEFT, false)]);
    assert_eq!(table.pass(10), [Point(0.9, 0.9), Button(LEFT, true)], "a vez passa logo a quem esperava");
}

#[test]
fn a_long_session_of_clicks_is_not_a_long_drag() {
    let mut table = two();
    for _ in 0..70 {
        table.act("a", Button(LEFT, true));
        table.act("a", Button(LEFT, false));
        table.pass(1000);
        table.act("b", Point(0.9, 0.9));
    }
    table.act("a", Button(LEFT, true));
    assert_eq!(table.act("b", Button(LEFT, true)), []);
}
