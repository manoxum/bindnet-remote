//! O agente é o adversário: vê tudo o que passa e pode guardar, trocar, repetir ou cortar.
use std::time::{Duration, Instant};

use bindnet_uac::lock::*;
use bindnet_uac::*;

struct Case {
    helper: Identity,
    controller: Identity,
    attempts: Attempts,
    now: Instant,
}

fn key() -> Identity {
    Identity::generate().unwrap().0
}

fn pin(digits: &str) -> Pin {
    Pin::typed(digits.as_bytes()).unwrap()
}

fn case() -> Case {
    Case { helper: key(), controller: key(), attempts: Attempts::default(), now: Instant::now() }
}

impl Case {
    fn ready(&self) -> Ready {
        Ready::new(&self.helper, vec![self.controller.public()], self.attempts, self.now).unwrap()
    }

    fn ask(&self, offer: &[u8], digits: &str) -> (Vec<u8>, Waiting) {
        ask(&self.controller, &self.helper.public(), offer, pin(digits), self.now).ok().unwrap()
    }
}

fn refusal<T>(result: Result<T, Refused>) -> Refused {
    result.err().expect("devia recusar")
}

/// Cada octeto trocado, e um a menos ou a mais.
fn spoiled(message: &[u8]) -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = (0..message.len()).map(|at| message.iter().enumerate().map(|(n, byte)| byte ^ u8::from(n == at)).collect()).collect();
    all.extend([vec![], message[1..].to_vec(), message[..message.len() - 1].to_vec(), [message, &[0]].concat()]);
    all
}

#[test]
fn the_pin_arrives_and_the_result_comes_back() {
    for unlocked in [true, false] {
        let mut case = case();
        let mut ready = case.ready();
        let (message, waiting) = case.ask(ready.message(), "2580");
        assert_eq!(waiting.left(), LIMIT - 1);
        let (who, pin, answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        assert_eq!((who, pin.digits(), case.attempts.used()), (case.controller.public(), b"2580".as_slice(), 1));
        assert_eq!(waiting.read(&answer.say(unlocked).unwrap(), case.now), Ok(unlocked));
    }
}

#[test]
fn nothing_outside_tells_the_length_or_the_result() {
    let case = case();
    for digits in ["2580", "12345678", &"7".repeat(32)] {
        let mut ready = case.ready();
        let (message, _) = case.ask(ready.message(), digits);
        assert_eq!((ready.message().len(), message.len()), (OFFER_SIZE, ASK_SIZE));
        assert!(!message.windows(4).any(|part| part == &digits.as_bytes()[..4]));
        let (.., answer) = ready.accept(&message, &mut case.attempts.clone(), case.now).ok().unwrap();
        assert_eq!(answer.say(digits.len() == 4).unwrap().len(), REPLY_SIZE);
    }
}

#[test]
fn only_digits_are_a_pin() {
    for bad in ["", "123", &"1".repeat(33), "12a4", "12 4", "-123", "١٢٣٤"] {
        assert!(Pin::typed(bad.as_bytes()).is_none(), "{bad}");
    }
}

#[test]
fn a_changed_offer_gets_no_pin() {
    let case = case();
    let ready = case.ready();
    for offer in spoiled(ready.message()) {
        refusal(ask(&case.controller, &case.helper.public(), &offer, pin("2580"), case.now));
    }
    // Um ajudante que não é o fixado ao ligar.
    let other = ask(&case.controller, &key().public(), ready.message(), pin("2580"), case.now);
    assert_eq!(refusal(other), Refused::Identity);
}

#[test]
fn a_changed_ask_neither_passes_nor_counts() {
    let mut case = case();
    let (mut first, now) = (case.ready(), case.now);
    let (message, _) = case.ask(first.message(), "2580");
    for changed in spoiled(&message) {
        // Oferta nova de cada vez, para nenhuma chegar ao limite de pedidos maus.
        refusal(case.ready().accept(&changed, &mut case.attempts, now));
    }
    // E na própria oferta, que continua a servir o pedido bom.
    for changed in spoiled(&message).into_iter().skip(60).take(10) {
        refusal(first.accept(&changed, &mut case.attempts, now));
    }
    assert_eq!(case.attempts.used(), 0);
    assert!(first.accept(&message, &mut case.attempts, now).is_ok());
}

#[test]
fn bad_asks_end_the_offer() {
    let mut case = case();
    let mut ready = case.ready();
    let (message, _) = case.ask(ready.message(), "2580");
    (0..16).for_each(|_| assert_eq!(refusal(ready.accept(&[], &mut case.attempts, case.now)), Refused::Malformed));
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
}

#[test]
fn who_may_not_unlock_is_refused() {
    let mut case = case();
    let mut ready = case.ready();
    let (message, _) = ask(&key(), &case.helper.public(), ready.message(), pin("2580"), case.now).ok().unwrap();
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Signature);
    assert_eq!(case.attempts.used(), 0);
}

#[test]
fn a_kept_pin_does_not_unlock_later() {
    let mut case = case();
    let mut ready = case.ready();
    let (message, _) = case.ask(ready.message(), "2580");
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now + OFFER_LIFE)), Refused::Expired);
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
    // Nem noutra oferta, nem duas vezes na mesma.
    assert_eq!(refusal(case.ready().accept(&message, &mut case.attempts, case.now)), Refused::Signature);
    let mut ready = case.ready();
    let (message, _) = case.ask(ready.message(), "2580");
    assert!(ready.accept(&message, &mut case.attempts, case.now + OFFER_LIFE - Duration::from_millis(1)).is_ok());
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
}

#[test]
fn three_pins_for_each_lock() {
    let mut case = case();
    for left in (0..LIMIT).rev() {
        let mut ready = case.ready();
        let (message, waiting) = case.ask(ready.message(), "2580");
        assert_eq!(waiting.left(), left);
        ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        // Relançar o ajudante não dá mais.
        case.attempts = Attempts::after(case.attempts.used());
    }
    for used in [LIMIT, LIMIT + 1, 255] {
        assert_eq!(refusal(Ready::new(&case.helper, vec![], Attempts::after(used), case.now)), Refused::Closed);
    }
}

#[test]
fn two_open_offers_do_not_share_an_attempt() {
    let mut case = case();
    let (mut one, mut two) = (case.ready(), case.ready());
    let (first, second) = (case.ask(one.message(), "1111").0, case.ask(two.message(), "2222").0);
    assert!(one.accept(&first, &mut case.attempts, case.now).is_ok());
    assert_eq!(refusal(two.accept(&second, &mut case.attempts, case.now)), Refused::Repeated);
    assert_eq!(case.attempts.used(), 1);
}

#[test]
fn a_changed_or_late_reply_says_nothing() {
    let run = || {
        let mut case = case();
        let mut ready = case.ready();
        let (message, waiting) = case.ask(ready.message(), "2580");
        let (.., answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        (waiting, answer.say(true).unwrap(), case.now)
    };
    for at in 0..spoiled(&[0; REPLY_SIZE]).len() {
        let (waiting, reply, now) = run();
        refusal(waiting.read(&spoiled(&reply)[at], now));
    }
    let (waiting, reply, now) = run();
    assert_eq!(waiting.read(&reply, now + REPLY_LIFE), Err(Refused::Expired));
    // A de outra vez também não.
    let (waiting, ..) = run();
    assert_eq!(waiting.read(&reply, now), Err(Refused::Signature));
}
