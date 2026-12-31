use std::time::Instant;

use bindnet_uac::*;

struct Case {
    helper: Helper,
    signer: Signer,
    /// Já passado o tempo de espera.
    later: Instant,
}

/// Uma chave nova, a sua pública e os bytes a guardar.
fn key() -> (PublicKey, Vec<u8>) {
    let (identity, secret) = Identity::generate().unwrap();
    (identity.public(), secret)
}

fn signer(secret: &[u8], challenge: &[u8]) -> Signer {
    Signer::answer(Identity::load(secret).unwrap(), challenge).unwrap()
}

fn case(authorized: &(PublicKey, Vec<u8>)) -> Case {
    let now = Instant::now();
    let (helper, challenge) = Helper::start(vec![authorized.0], now).unwrap();
    assert_eq!(challenge.len(), CHALLENGE_SIZE);
    Case { helper, signer: signer(&authorized.1, &challenge), later: now + GRACE }
}

const CLICK: Gesture = Gesture::Button(0, true);

#[test]
fn a_signed_gesture_passes_once() {
    let owner = key();
    let mut case = case(&owner);
    for gesture in [Gesture::Move(-3, 7), CLICK, Gesture::Wheel(0, 120), Gesture::Key(Key::Escape, true)] {
        let message = case.signer.sign(gesture);
        assert_eq!(message.len(), GESTURE_SIZE);
        assert_eq!(case.helper.gesture(&message, case.later), Ok(gesture));
        assert_eq!(case.helper.gesture(&message, case.later), Err(Refused::Repeated));
    }
    assert_eq!(case.helper.controller(), Some(owner.0));
}

#[test]
fn any_changed_byte_or_another_key_is_refused() {
    let owner = key();
    let mut case = case(&owner);
    let message = case.signer.sign(CLICK);
    for at in [0, 1, 20, 26, message.len() - 1] {
        let mut forged = message.clone();
        forged[at] ^= 1;
        assert!(case.helper.gesture(&forged, case.later).is_err(), "byte {at}");
    }
    assert_eq!(case.helper.gesture(&message[1..], case.later), Err(Refused::Malformed));
    let mut challenge = vec![1];
    challenge.extend_from_slice(&message[1..17]);
    let intruder = key();
    let forged = signer(&intruder.1, &challenge).sign(CLICK);
    assert_eq!(case.helper.gesture(&forged, case.later), Err(Refused::Signature));
    assert_eq!(case.helper.gesture(&message, case.later), Ok(CLICK));
}

#[test]
fn nothing_from_another_prompt_or_computer_works() {
    let owner = key();
    let (mut first, mut second) = (case(&owner), case(&owner));
    let message = first.signer.sign(CLICK);
    assert_eq!(second.helper.gesture(&message, second.later), Err(Refused::Session));
}

#[test]
fn nothing_is_pressed_as_the_prompt_appears() {
    let owner = key();
    let now = Instant::now();
    let (mut helper, challenge) = Helper::start(vec![owner.0], now).unwrap();
    let mut signer = signer(&owner.1, &challenge);
    for _ in 0..40 {
        assert_eq!(helper.gesture(&signer.sign(CLICK), now), Err(Refused::TooSoon));
    }
    assert_eq!(helper.gesture(&signer.sign(Gesture::Move(1, 1)), now), Ok(Gesture::Move(1, 1)));
}

#[test]
fn it_expires_and_a_flood_closes_it() {
    let owner = key();
    let mut case = case(&owner);
    let late = case.signer.sign(CLICK);
    assert_eq!(case.helper.gesture(&late, case.later + SESSION_LIFE), Err(Refused::Expired));
    for _ in 0..16 {
        let _ = case.helper.gesture(b"lixo", case.later);
    }
    assert_eq!(case.helper.gesture(&late, case.later), Err(Refused::Closed));
}

#[test]
fn keys_are_written_as_hex() {
    let (public, _) = key();
    let hex: String = public.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(parse_key(&hex), Some(public));
    assert_eq!(parse_key(&hex[1..]), None);
    assert_eq!(parse_key(&hex.replace(&hex[..1], "g")), None);
    assert_eq!(fingerprint(&public).len(), 16 * 4 + 15);
}
