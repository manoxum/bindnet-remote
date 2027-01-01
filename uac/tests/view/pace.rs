//! O ritmo e o fim da conversa.
use super::answer::{look, paint};
use super::picture::prompt;
use super::talk::Both;
use super::*;

/// O que muda sai a ritmo fixo, e nunca na altura em que mudou: era o ritmo das teclas.
#[test]
fn changes_leave_only_at_the_fixed_pace() {
    let first = prompt(456, 376, 1);
    let mut both = Both::new(Some(look(&first)));
    let (mut number, mut last) = (0, None::<Instant>);
    for step in 0..300 {
        // Muda a tempos irregulares.
        if step % 7 == 0 || step % 11 == 0 {
            both.screen.now = Ok(Some(look(&paint(&first, (step, 30)))));
        }
        for seen in both.after(10).unwrap() {
            assert_eq!(seen, Seen::Picture(number + 1));
            number += 1;
            assert!(last.is_none_or(|last| both.now.duration_since(last) == Duration::from_millis(500)));
            last = Some(both.now);
            both.say(Reply::Shown(number)).unwrap();
        }
    }
    assert_eq!(number, 6);
}

/// Parado: capta-se duas vezes por segundo e só vai um sinal de vez em quando.
#[test]
fn a_still_prompt_costs_a_signal() {
    let mut both = Both::armed(&prompt(456, 376, 1));
    both.screen.looks = 0;
    let mut sent = 0;
    for step in 0..200 {
        both.now += Duration::from_millis(10);
        while let Some(message) = both.talk.next(both.now, &mut both.screen).unwrap() {
            assert_eq!(both.viewer.open(&message, both.now), Ok(vec![]));
            sent += 1;
        }
        assert!(!both.talk.idle(both.now).is_zero(), "não pode ficar a rodar sem parar");
        if step % 20 == 0 {
            let signal = both.viewer.seal(&[], both.now).unwrap();
            both.talk.hear(&signal, both.now, &mut both.screen).unwrap();
        }
    }
    assert!((4..=5).contains(&both.screen.looks), "{}", both.screen.looks);
    assert!((9..=11).contains(&sent), "{sent}");
}

#[test]
fn the_end_is_said_and_leaving_is_heard() {
    let mut both = Both::armed(&prompt(456, 376, 1));
    assert_eq!(both.say(Reply::Leave), Ok(false));
    let over = both.talk.end(both.now).unwrap();
    assert_eq!(both.board.take(&both.viewer.open(&over, both.now).unwrap()), Ok(Seen::Over));
}
