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
    fn request(&self) -> Request {
        Request::new(self.now).unwrap()
    }

    fn ready(&self, request: &Request) -> Ready {
        Ready::new(&self.helper, vec![self.controller.public()], self.attempts, request.message(), self.now).unwrap()
    }

    fn ask(&self, who: &Identity, request: Request, offer: &[u8], digits: &str) -> Result<(Vec<u8>, Waiting), Refused> {
        ask(who, &self.helper.public(), request, offer, pin(digits), self.now)
    }

    fn start(&self, digits: &str) -> (Ready, Vec<u8>, Waiting) {
        let request = self.request();
        let ready = self.ready(&request);
        let (message, waiting) = self.ask(&self.controller, request, ready.message(), digits).ok().unwrap();
        (ready, message, waiting)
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
    for outcome in [Outcome::Opened, Outcome::Wrong, Outcome::Untried] {
        let mut case = case();
        let (mut ready, message, waiting) = case.start("2580");
        assert_eq!(waiting.left(), LIMIT - 1);
        let (who, pin, answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        assert_eq!((who, pin.digits(), case.attempts.left()), (case.controller.public(), b"2580".as_slice(), LIMIT - 1));
        assert_eq!(waiting.read(&answer.say(outcome).unwrap(), case.now), Ok(outcome));
    }
}

#[test]
fn nothing_outside_tells_the_length_or_the_result() {
    let case = case();
    for (digits, outcome) in [("2580", Outcome::Opened), ("12345678", Outcome::Wrong), (&"7".repeat(32), Outcome::Untried)] {
        let (mut ready, message, _) = case.start(digits);
        assert_eq!((ready.message().len(), message.len()), (OFFER_SIZE, ASK_SIZE));
        assert!(!message.windows(4).any(|part| part == &digits.as_bytes()[..4]));
        let (.., answer) = ready.accept(&message, &mut case.attempts.clone(), case.now).ok().unwrap();
        assert_eq!(answer.say(outcome).unwrap().len(), REPLY_SIZE);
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
    for at in 0..spoiled(&[0; OFFER_SIZE]).len() {
        let request = case.request();
        let offer = &spoiled(case.ready(&request).message())[at];
        refusal(case.ask(&case.controller, request, offer, "2580"));
    }
    // Um ajudante que não é o fixado ao ligar.
    let request = case.request();
    let ready = case.ready(&request);
    let other = ask(&case.controller, &key().public(), request, ready.message(), pin("2580"), case.now);
    assert_eq!(refusal(other), Refused::Identity);
}

#[test]
fn a_changed_ask_neither_passes_nor_counts() {
    let mut case = case();
    let many = spoiled(&[0; ASK_SIZE]).len();
    for start in (0..many).step_by(15) {
        // Sempre contra a oferta para que se escreveu, abaixo do limite de maus: no fim, o pedido intacto ainda passa.
        let (mut ready, message, _) = case.start("2580");
        for changed in spoiled(&message).iter().skip(start).take(15) {
            refusal(ready.accept(changed, &mut case.attempts, case.now));
        }
        assert_eq!(case.attempts, Attempts::default());
        assert!(ready.accept(&message, &mut case.attempts, case.now).is_ok());
        case.attempts.reset();
    }
}

#[test]
fn bad_asks_end_the_offer() {
    let mut case = case();
    let (mut ready, message, _) = case.start("2580");
    (0..16).for_each(|_| assert_eq!(refusal(ready.accept(&[], &mut case.attempts, case.now)), Refused::Malformed));
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
}

#[test]
fn who_may_not_unlock_is_refused() {
    let mut case = case();
    let request = case.request();
    let mut ready = case.ready(&request);
    let (message, _) = case.ask(&key(), request, ready.message(), "2580").ok().unwrap();
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Signature);
    assert_eq!(case.attempts, Attempts::default());
}

#[test]
fn a_kept_pin_does_not_unlock_later() {
    let mut case = case();
    let (mut ready, message, _) = case.start("2580");
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now + OFFER_LIFE)), Refused::Expired);
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
    // Nem noutra oferta, nem duas vezes na mesma.
    assert_eq!(refusal(case.start("2580").0.accept(&message, &mut case.attempts, case.now)), Refused::Signature);
    let (mut ready, message, _) = case.start("2580");
    assert!(ready.accept(&message, &mut case.attempts, case.now + OFFER_LIFE - Duration::from_millis(1)).is_ok());
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
}

impl Case {
    fn miss(&mut self) {
        let (mut ready, message, waiting) = self.start("2580");
        let left = self.attempts.left();
        ready.accept(&message, &mut self.attempts, self.now).ok().unwrap();
        assert_eq!((waiting.left(), self.attempts.left()), (left - 1, left - 1));
        // Relançar o ajudante ou reiniciar não dá mais.
        self.attempts = Attempts::read(&self.attempts.bytes());
    }

    /// Diz-se, assinado, que não há mais; e um PIN nem se cifra nem se aceita.
    fn is_over(&mut self) {
        let request = self.request();
        let mut ready = self.ready(&request);
        assert_eq!((self.attempts.left(), ready.message().len()), (0, OFFER_SIZE));
        assert_eq!(request.left(&self.helper.public(), ready.message(), self.now), Ok(0));
        assert_eq!(refusal(self.ask(&self.controller, request, ready.message(), "2580")), Refused::Closed);
        assert_eq!(refusal(ready.accept(&[0; ASK_SIZE], &mut self.attempts, self.now)), Refused::Closed);
    }
}

#[test]
fn an_ordinary_unlock_gives_three_more_but_not_past_six_in_a_row() {
    let mut case = case();
    (0..LIMIT).for_each(|_| case.miss());
    case.is_over();
    case.attempts.unlocked();
    (0..STREAK - LIMIT).for_each(|_| case.miss());
    // Desbloquear como sempre, as vezes que for, já não chega: só um PIN de longe que abra, ou «Voltar a permitir».
    for _ in 0..3 {
        case.is_over();
        case.attempts.unlocked();
    }
    case.attempts.reset();
    assert_eq!(case.attempts, Attempts::default());
}

#[test]
fn the_row_ends_in_the_middle_of_a_lock() {
    let mut case = case();
    for misses in [2, 2, 1] {
        (0..misses).for_each(|_| case.miss());
        case.attempts.unlocked();
    }
    assert_eq!(case.attempts.left(), 1);
    case.miss();
    case.is_over();
}

#[test]
fn an_unused_attempt_is_given_back_once() {
    let mut case = case();
    case.miss();
    let before = case.attempts;
    let (mut ready, message, _) = case.start("2580");
    let (.., mut answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
    assert_ne!(case.attempts, before);
    assert!(answer.give_back(&mut case.attempts));
    assert_eq!(case.attempts, before);
    assert!(!answer.give_back(&mut case.attempts));
    assert_eq!(case.attempts, before);
    // O mesmo PIN não passa outra vez por a tentativa ter voltado.
    assert_eq!(refusal(ready.accept(&message, &mut case.attempts, case.now)), Refused::Closed);
}

#[test]
fn nothing_is_given_back_if_the_attempts_changed_meanwhile() {
    for change in [Attempts::unlocked, Attempts::reset, |all: &mut Attempts| *all = Attempts::read(&[])] {
        let mut case = case();
        let (mut ready, message, _) = case.start("2580");
        let (.., mut answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        change(&mut case.attempts);
        let now = case.attempts;
        assert!(!answer.give_back(&mut case.attempts));
        assert_eq!(case.attempts, now);
    }
}

#[test]
fn unreadable_attempts_are_all_spent() {
    for bad in [&[][..], &[0], &[0, 0, 0], &[LIMIT + 1, STREAK], &[0, STREAK + 1], &[2, 1], &[255, 255]] {
        assert_eq!(Attempts::read(bad).left(), 0, "{bad:?}");
    }
    assert_eq!(Attempts::read(&[0, 0]), Attempts::default());
}

#[test]
fn an_old_offer_is_not_an_answer_to_a_new_request() {
    let case = case();
    let (request, again) = (case.request(), case.request());
    let (ready, pinned) = (case.ready(&request), case.helper.public());
    let last = case.now + OFFER_LIFE - Duration::from_millis(1);
    assert_eq!(request.left(&pinned, ready.message(), last), Ok(LIMIT));
    assert_eq!(again.left(&pinned, ready.message(), case.now), Err(Refused::Signature));
    // Guardada pelo agente e entregue tarde.
    assert_eq!(request.left(&pinned, ready.message(), case.now + OFFER_LIFE), Err(Refused::Expired));
    let late = ask(&case.controller, &pinned, request, ready.message(), pin("2580"), case.now + OFFER_LIFE);
    assert_eq!(refusal(late), Refused::Expired);
    for bad in [&[][..], &[0; REQUEST_SIZE], &again.message()[1..]] {
        assert_eq!(refusal(Ready::new(&case.helper, vec![], case.attempts, bad, case.now)), Refused::Malformed);
    }
}

#[test]
fn two_open_offers_do_not_share_an_attempt() {
    let mut case = case();
    let ((mut one, first, _), (mut two, second, _)) = (case.start("1111"), case.start("2222"));
    assert!(one.accept(&first, &mut case.attempts, case.now).is_ok());
    assert_eq!(refusal(two.accept(&second, &mut case.attempts, case.now)), Refused::Repeated);
    assert_eq!(case.attempts.left(), LIMIT - 1);
}

#[test]
fn a_changed_or_late_reply_says_nothing() {
    let run = || {
        let mut case = case();
        let (mut ready, message, waiting) = case.start("2580");
        let (.., answer) = ready.accept(&message, &mut case.attempts, case.now).ok().unwrap();
        (waiting, answer.say(Outcome::Opened).unwrap(), case.now)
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
