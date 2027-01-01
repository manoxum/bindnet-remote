//! A imagem que muda debaixo do dedo: quem carrega a pensar na anterior não aprova nada.
use super::answer::{Seat, look, paint};
use super::picture::{give, prompt};
use super::*;

/// Mostrada, com «Responder» carregado há muito.
fn ready(picture: &Picture) -> Seat {
    let mut seat = Seat::new();
    seat.show(picture).arm(picture).after(5000);
    seat
}

#[test]
fn another_size_starts_the_wait_again() {
    let (small, large) = (prompt(456, 376, 1), prompt(456, 500, 1));
    let mut seat = ready(&small);
    seat.show(&large).after(799);
    assert_eq!(seat.click(&large), Ok(Act::Refuse));
    assert_eq!(seat.say(Reply::Press(2, Key::Escape), &large), Ok(Act::Refuse));
    seat.after(1);
    assert_eq!(seat.click(&large), Ok(Act::Click(40, 300)));
}

/// O clique é em (40, 300): coluna 0, linha 4.
#[test]
fn a_button_that_just_changed_waits_to_be_noticed() {
    let first = prompt(456, 376, 1);
    for (at, near) in [((40, 300), true), ((70, 250), true), ((130, 300), false), ((40, 190), false)] {
        let second = paint(&first, at);
        let mut seat = ready(&first);
        seat.show(&second).after(299);
        let expected = if near { Act::Refuse } else { Act::Click(40, 300) };
        assert_eq!(seat.click(&second), Ok(expected), "{at:?}");
        seat.after(301);
        assert_eq!(seat.click(&second), Ok(Act::Click(40, 300)), "{at:?}");
    }
}

/// Outra mudança longe dali não faz esquecer a primeira.
#[test]
fn a_change_is_remembered_behind_a_later_one() {
    let first = prompt(456, 376, 1);
    let second = paint(&first, (40, 300));
    let third = paint(&second, (400, 30));
    let mut seat = ready(&first);
    seat.show(&second).after(100).show(&third).after(100);
    assert_eq!(seat.click(&third), Ok(Act::Refuse));
}

#[test]
fn keys_that_accept_wait_for_any_change() {
    let first = prompt(456, 376, 1);
    let second = paint(&first, (400, 30));
    for (key, ready_at_once) in [(Key::Enter, false), (Key::Tab, false), (Key::Escape, true)] {
        let mut seat = ready(&first);
        seat.show(&second).after(299);
        let expected = if ready_at_once { Act::Press(key) } else { Act::Refuse };
        assert_eq!(seat.say(Reply::Press(2, key), &second), Ok(expected), "{key:?}");
        seat.after(300);
        assert_eq!(seat.say(Reply::Press(2, key), &second), Ok(Act::Press(key)), "{key:?}");
    }
}

/// Parado não gasta nada; com um botão realçado seguem só os quadrados dele, e uma de cada vez.
#[test]
fn only_what_changed_is_sent() {
    let first = prompt(456, 376, 1);
    let hovered = paint(&first, (40, 300));
    let mut seat = Seat::new();
    seat.show(&first);
    assert!(seat.desk.show(look(&first)).is_none());
    let pieces = seat.desk.show(look(&hovered)).unwrap();
    assert!(pieces.iter().map(Vec::len).sum::<usize>() < 200);
    assert!(seat.desk.show(look(&first)).is_none(), "a anterior ainda não foi vista");
    assert_eq!(give(&mut seat.board, &pieces), Ok(Seen::Picture(2)));
    assert_eq!(seat.board.picture(), Some(&hovered));
}

/// O agente é o adversário: guarda um clique dado cedo demais e entrega-o quando a espera já passou.
#[test]
fn an_early_click_held_back_still_does_not_count() {
    let first = prompt(456, 376, 1);
    let lag = |millis| Some(Duration::from_millis(millis));
    let mut seat = Seat::new();
    seat.show(&first).arm(&first).after(1000);
    let click = Reply::Click(1, 40, 300).write();
    assert_eq!(seat.desk.hear(&click, seat.now, lag(201), || Some(look(&first))), Ok(Act::Refuse), "escrito aos 799 ms");
    assert_eq!(seat.desk.hear(&click, seat.now, lag(200), || Some(look(&first))), Ok(Act::Click(40, 300)));
    let second = paint(&first, (40, 300));
    seat.after(5000).show(&second).after(400);
    for message in [Reply::Click(2, 40, 300), Reply::Press(2, Key::Enter)] {
        assert_eq!(seat.desk.hear(&message.write(), seat.now, lag(101), || Some(look(&second))), Ok(Act::Refuse), "viu-o há 299 ms");
    }
    assert_eq!(seat.desk.hear(&Reply::Click(2, 40, 300).write(), seat.now, lag(100), || Some(look(&second))), Ok(Act::Click(40, 300)));
}
