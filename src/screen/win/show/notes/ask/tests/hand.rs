//! Teclas e cliques: quando são do pedido, e quando contam.
use super::*;

const WAIT: u64 = 700;

#[test]
fn a_key_answers_only_when_pressed_and_let_go_here() {
    let now = Instant::now();
    let mut ask = armed(now);
    assert!(!ask.owns(Key::Enter), "a que já vinha premida é do outro computador, até ao largar");
    assert_eq!(ask.key_up(Key::Enter, true, at(now, 1000)), None);
    ask.key_down(Key::Enter, true, at(now, 1200));
    assert_eq!(ask.key_up(Key::Tab, true, at(now, 1250)), None);
    assert_eq!(ask.key_up(Key::Enter, true, at(now, 1300)), Some(Reply::Press(7, Key::Enter)));
    assert!(!ask.owns(Key::Enter));
}

#[test]
fn a_held_escape_leaves_and_does_not_answer() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.key_down(Key::Escape, true, at(now, 2000));
    assert!(!ask.leaves(Key::Escape, at(now, 4900)) && ask.leaves(Key::Escape, at(now, 5000)));
    assert_eq!(ask.key_up(Key::Escape, true, at(now, 5100)), None);
}

#[test]
fn combinations_are_not_answers() {
    let now = Instant::now();
    for (down, up) in [(false, true), (true, false)] {
        let mut ask = armed(now);
        ask.key_down(Key::Escape, down, at(now, 1000));
        assert!(ask.owns(Key::Escape), "mas também não seguem para o outro");
        assert_eq!(ask.key_up(Key::Escape, up, at(now, 1100)), None);
    }
}

#[test]
fn a_key_held_past_the_end_stays_ours() {
    let now = Instant::now();
    for end in [Pane::Gone, Pane::Unknown, Pane::Identity] {
        let mut ask = armed(now);
        ask.key_down(Key::Enter, true, at(now, 1000));
        ask.take(end, at(now, 1100));
        assert!(ask.owns(Key::Enter), "a repetição dela não pode chegar lá como nova");
        ask.take(picture(8, (456, 376)), at(now, 1200));
        assert_eq!(ask.key_up(Key::Enter, true, at(now, 1300)), None, "nem responder ao seguinte");
        assert!(!ask.owns(Key::Enter));
    }
    let mut ask = armed(now);
    ask.key_down(Key::Enter, true, at(now, 1000));
    ask.let_go();
    assert!(!ask.owns(Key::Enter), "sem foco, o largar não chega cá");
}

#[test]
fn a_press_too_early_does_not_count_when_let_go_late() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.touch(1, (5, 5), at(now, WAIT - 1));
    assert_eq!(ask.click(1, (5, 5), at(now, 3000)), None);
    ask.key_down(Key::Enter, true, at(now, WAIT - 1));
    assert_eq!(ask.key_up(Key::Enter, true, at(now, WAIT + 50)), None);
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 3000)), Some(Reply::Click(7, 5, 5)));
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 3200)), None, "um duplo clique responde uma vez");
}

/// Alguém mexeu no outro computador: cliques e Enter deixam de contar, a Esc não, e o pedido seguinte começa limpo.
#[test]
fn with_someone_there_only_escape_answers() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.touch(1, (5, 5), at(now, 3000));
    ask.key_down(Key::Enter, true, at(now, 3000));
    ask.take(Pane::Local, at(now, 3010));
    assert_eq!(ask.click(1, (5, 5), at(now, 3020)), None);
    assert_eq!(ask.key_up(Key::Enter, true, at(now, 3020)), None);
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 3100)), None);
    let scene = ask.scene("Finanças", at(now, 3100)).unwrap();
    assert_eq!(scene.title, "Responda no outro computador");
    assert!(!scene.ask.unwrap().armed);
    ask.key_down(Key::Escape, true, at(now, 3200));
    assert_eq!(ask.key_up(Key::Escape, true, at(now, 3250)), Some(Reply::Press(7, Key::Escape)));
    ask.take(Pane::Gone, at(now, 3300));
    ask.take(Pane::Local, at(now, 3300));
    ask.take(picture(8, (456, 376)), at(now, 3400));
    assert_eq!(ask.scene("Finanças", at(now, 3400)).unwrap().title, "Permitir este pedido?");
}
