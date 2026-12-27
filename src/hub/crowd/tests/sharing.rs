//! O teclado, a pessoa sentada, nós antigos e quem parou.
use super::{A, CTRL, LEFT, two};
use crate::hub::crowd::arbiter::Refusal;
use crate::input::Act::{Button, Key, Motion, Point};

#[test]
fn a_modifier_of_one_never_touches_the_click_of_another() {
    let mut table = two();
    table.act("a", Key(CTRL, true));
    assert_eq!(table.act("b", Button(LEFT, true)), []);
    assert_eq!(table.act("a", Key(CTRL, false)), [Key(CTRL, false)]);
    assert_eq!(table.pass(600)[..2], [Point(0.9, 0.9), Button(LEFT, true)]);
}

#[test]
fn the_keyboard_belongs_to_who_clicked_last() {
    let mut table = two();
    table.act("a", Key(A, true));
    table.act("a", Key(A, false));
    table.pass(500);
    assert_eq!(table.act("b", Key(A, true)), []);
    assert_eq!(table.act("b", Key(A, false)), []);
    assert_eq!(table.refused(), [("b".into(), Refusal::Keyboard("a".into()))]);
    table.act("b", Button(LEFT, true));
    table.act("b", Button(LEFT, false));
    assert!(table.0.typing("b"));
    table.pass(500);
    assert_eq!(table.act("b", Key(A, true)), [Key(A, true)]);
    assert_eq!(table.act("b", Key(A, false)), [Key(A, false)]);
    // Quieto o bastante, já não o prende.
    table.pass(10_000);
    assert_eq!(table.act("a", Key(A, true)), [Key(A, true)]);
}

#[test]
fn typing_without_a_pause_does_not_lock_the_others_out() {
    let mut table = two();
    let mut done = vec![];
    for step in 0..12 {
        table.act("a", Key(A, true));
        table.act("a", Key(A, false));
        if step == 2 {
            table.act("b", Button(LEFT, true));
            table.act("b", Button(LEFT, false));
        }
        done.extend(table.pass(80));
    }
    assert_eq!(done, [Point(0.9, 0.9), Button(LEFT, true), Button(LEFT, false)]);
}

#[test]
fn the_person_at_the_computer_comes_first() {
    let mut table = two();
    table.act("a", Button(LEFT, true));
    table.0.person(table.1);
    assert_eq!(std::mem::take(&mut table.0.done), [Button(LEFT, false)]);
    assert_eq!(table.act("b", Button(LEFT, true)), []);
    assert_eq!(table.act("b", Key(A, true)), []);
    assert_eq!(table.refused(), [("b".into(), Refusal::Seated)]);
    assert_eq!(table.pass(700), []);
    assert_eq!(table.pass(200), [Point(0.9, 0.9), Button(LEFT, true)]);
}

#[test]
fn an_old_node_still_sees_the_pointer_move() {
    let mut table = two();
    assert_eq!(table.act("old", Point(0.4, 0.4)), [Point(0.4, 0.4)]);
    assert_eq!(table.act("a", Button(LEFT, true)), [], "a vez ainda é dele");
    table.pass(500);
    assert_eq!(table.act("old", Motion(1.0, 1.0)), [], "com outro a arrastar não o puxa");
    assert_eq!(table.act("a", Button(LEFT, false)), [Button(LEFT, false)]);
}

#[test]
fn who_stopped_no_longer_counts() {
    let mut table = two();
    table.pass(29_000);
    table.act("b", Point(0.8, 0.8));
    table.pass(2_000);
    assert_eq!(table.act("b", Point(0.7, 0.7)), [Point(0.7, 0.7)], "a parou há mais de meio minuto");
}
