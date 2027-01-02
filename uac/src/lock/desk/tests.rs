use std::time::Duration;

use super::super::{LIMIT, OFFER_LIFE, Request, STREAK, ask};
use super::*;

struct Fake {
    authorized: Vec<PublicKey>,
    kept: Attempts,
    full: bool,
    done: Attempted,
    written: Vec<Vec<u8>>,
}

impl Keeper for Fake {
    fn authorized(&self) -> Vec<PublicKey> {
        self.authorized.clone()
    }
    fn attempts(&self) -> Attempts {
        self.kept
    }
    fn change<T>(&mut self, change: impl FnOnce(&mut Attempts) -> T) -> Option<T> {
        let mut after = self.kept;
        let done = change(&mut after);
        if self.full && after != self.kept {
            return None;
        }
        self.kept = after;
        Some(done)
    }
    fn attempt(&mut self, _: &PublicKey, pin: Pin) -> Attempted {
        self.written.push(pin.digits().to_vec());
        self.done
    }
}

fn start(outcome: Outcome, ours: bool) -> (Identity, PublicKey, Desk<Fake>) {
    let (me, helper) = (Identity::generate().unwrap().0, Identity::generate().unwrap().0);
    let keeper = Fake { authorized: vec![me.public()], kept: Attempts::default(), full: false, done: Attempted { outcome, ours }, written: vec![] };
    let pinned = helper.public();
    (me, pinned, Desk::new(helper, keeper))
}

/// `None`: não se aceitou.
fn once(me: &Identity, pinned: &PublicKey, desk: &mut Desk<Fake>) -> Option<Outcome> {
    let now = Instant::now();
    let request = Request::new(now).unwrap();
    let offer = desk.hear(request.message(), now);
    let (message, waiting) = ask(me, pinned, request, &offer, Pin::typed(b"2580").unwrap(), now).ok()?;
    waiting.read(&desk.hear(&message, now), now).ok()
}

#[test]
fn what_happened_is_told_and_counted() {
    for (outcome, ours, left) in
        [(Outcome::Wrong, false, LIMIT - 2), (Outcome::Untried, false, LIMIT - 1), (Outcome::Opened, true, LIMIT), (Outcome::Opened, false, LIMIT)]
    {
        let (me, pinned, mut desk) = start(Outcome::Wrong, false);
        assert_eq!(once(&me, &pinned, &mut desk), Some(Outcome::Wrong));
        desk.keeper.done = Attempted { outcome, ours };
        assert_eq!(once(&me, &pinned, &mut desk), Some(outcome));
        assert_eq!(desk.keeper.kept.left(), left, "{outcome:?}");
        // Abrir nunca apaga a falha de antes, e só conta como outra se alguém mexeu cá.
        let mut more = 0;
        desk.keeper.done = Attempted { outcome: Outcome::Wrong, ours: false };
        while desk.keeper.kept.left() > 0 {
            once(&me, &pinned, &mut desk);
            desk.keeper.kept.unlocked();
            more += 1;
        }
        assert_eq!(more, STREAK - if ours || outcome == Outcome::Untried { 1 } else { 2 }, "{outcome:?}");
    }
}

/// O serviço vê o desbloqueio ao mesmo tempo que o ajudante, e pode guardar primeiro.
#[test]
fn a_right_pin_never_counts_as_a_failure() {
    let mut attempts = Attempts::default();
    for first in [false, true].repeat(9) {
        attempts.spend(attempts.left()).unwrap();
        if first {
            attempts.unlocked();
        }
        attempts.opened();
        assert_eq!(attempts, Attempts::default());
    }
}

#[test]
fn nothing_is_written_past_the_limits_or_without_keeping_the_count() {
    let (me, pinned, mut desk) = start(Outcome::Wrong, false);
    desk.keeper.full = true;
    assert_eq!(once(&me, &pinned, &mut desk), None);
    assert!(desk.keeper.written.is_empty());
    desk.keeper.full = false;
    for left in 1..=STREAK + 1 {
        assert_eq!(once(&me, &pinned, &mut desk).is_some(), left <= STREAK);
        if left == LIMIT {
            assert_eq!(once(&me, &pinned, &mut desk), None);
            desk.keeper.kept.unlocked();
        }
    }
    assert_eq!(desk.keeper.written.len(), usize::from(STREAK));
}

#[test]
fn only_the_newest_offer_counts_once_and_soon() {
    let (me, pinned, mut desk) = start(Outcome::Wrong, false);
    let now = Instant::now();
    let mut asked = |at: Instant| {
        let request = Request::new(at).unwrap();
        let offer = desk.hear(request.message(), at);
        (ask(&me, &pinned, request, &offer, Pin::typed(b"2580").unwrap(), at).unwrap().0, offer)
    };
    let ((old, _), (new, _)) = (asked(now), asked(now));
    assert!(desk.hear(&old, now).is_empty() && desk.hear(&[], now).is_empty() && desk.hear(&[9; 400], now).is_empty());
    assert!(!desk.hear(&new, now).is_empty() && desk.hear(&new, now).is_empty());
    assert_eq!(desk.keeper.written.len(), 1);
    let request = Request::new(now).unwrap();
    let offer = desk.hear(request.message(), now);
    let (late, _) = ask(&me, &pinned, request, &offer, Pin::typed(b"2580").unwrap(), now).unwrap();
    assert!(desk.hear(&late, now + OFFER_LIFE + Duration::from_secs(1)).is_empty());
    desk.keeper.authorized.clear();
    assert!(desk.hear(Request::new(now).unwrap().message(), now).is_empty(), "sem ninguém autorizado não há oferta");
}
