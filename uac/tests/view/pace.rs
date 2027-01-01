//! O ritmo e o fim da conversa.
use super::picture::prompt;
use super::talk::Both;
use super::*;

/// Parado: capta-se dez vezes por segundo e só vai um sinal de vez em quando.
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
    assert!((19..=21).contains(&both.screen.looks), "{}", both.screen.looks);
    assert!((9..=11).contains(&sent), "{sent}");
}

#[test]
fn the_end_is_said_and_leaving_is_heard() {
    let mut both = Both::armed(&prompt(456, 376, 1));
    assert_eq!(both.say(Reply::Leave), Ok(false));
    let over = both.talk.end(both.now).unwrap();
    assert_eq!(both.board.take(&both.viewer.open(&over, both.now).unwrap()), Ok(Seen::Over));
}
