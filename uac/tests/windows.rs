//! As janelas de administrador: o teclado inteiro, mas nunca com o que serve para um UAC.
use std::time::{Duration, Instant};

use bindnet_uac::*;

const LETTER: Gesture = Gesture::Scan(0x1E, false, true);
const CTRL: Gesture = Gesture::Scan(0x1D, true, true);

fn start(mode: Mode, now: Instant, authorized: &[PublicKey], secret: &[u8]) -> (Helper, Signer) {
    let (helper, challenge) = Helper::start(mode, authorized.to_vec(), now).unwrap();
    (helper, Signer::answer(Identity::load(secret).unwrap(), &challenge).unwrap())
}

#[test]
fn only_a_window_session_takes_the_whole_keyboard() {
    let (now, (identity, secret)) = (Instant::now(), Identity::generate().unwrap());
    let later = now + Duration::from_secs(1);
    let (mut window, mut signer) = start(Mode::Window, now, &[identity.public()], &secret);
    for gesture in [LETTER, CTRL, Gesture::Scan(0x1E, false, false), Gesture::Hold, Gesture::Move(1, 2)] {
        assert_eq!(window.gesture(&signer.sign(gesture), later), Ok(gesture));
    }
    let (mut prompt, mut signer) = start(Mode::Prompt, now, &[identity.public()], &secret);
    for gesture in [LETTER, Gesture::Hold] {
        assert_eq!(prompt.gesture(&signer.sign(gesture), later), Err(Refused::Mode));
    }
}

/// O agente é o adversário: mostra ao controlador a sessão do UAC como se fosse a de uma janela.
#[test]
fn a_window_gesture_never_answers_a_prompt() {
    let (now, (identity, secret)) = (Instant::now(), Identity::generate().unwrap());
    let (mut prompt, mut challenge) = Helper::start(Mode::Prompt, vec![identity.public()], now).unwrap();
    challenge[0] = 3;
    let mut fooled = Signer::answer(identity, &challenge).unwrap();
    let click = fooled.sign(Gesture::Button(0, true));
    assert_eq!(prompt.gesture(&click, now + Duration::from_secs(1)), Err(Refused::Signature));
    assert!(signed_by(Mode::Window, &[Identity::load(&secret).unwrap().public()], &click));
    assert!(!signed_by(Mode::Prompt, &[Identity::load(&secret).unwrap().public()], &click));
}

#[test]
fn a_second_authorized_computer_waits_without_closing_the_session() {
    let (now, (first, one), (second, two)) = (Instant::now(), Identity::generate().unwrap(), Identity::generate().unwrap());
    let (mut helper, challenge) = Helper::start(Mode::Window, vec![first.public(), second.public()], now).unwrap();
    let [mut first, mut second] = [one, two].map(|secret| Signer::answer(Identity::load(&secret).unwrap(), &challenge).unwrap());
    assert!(helper.gesture(&first.sign(Gesture::Move(1, 1)), now).is_ok());
    for _ in 0..50 {
        assert_eq!(helper.gesture(&second.sign(Gesture::Move(1, 1)), now), Err(Refused::Busy));
    }
    assert!(helper.gesture(&first.sign(Gesture::Move(1, 1)), now).is_ok());
}

#[test]
fn a_held_key_repeats_and_is_let_go_when_nobody_confirms_it() {
    let (start, mut held) = (Instant::now(), Held::default());
    let at = |millis| start + Duration::from_millis(millis);
    held.see(CTRL, at(0));
    assert_eq!(held.due(at(5000)), None, "o Ctrl não se repete");
    held.see(LETTER, at(0));
    assert_eq!(held.due(at(399)), None);
    assert_eq!(held.due(at(400)), Some(LETTER));
    assert_eq!(held.due(at(410)), None);
    assert_eq!(held.due(at(433)), Some(LETTER));
    held.see(Gesture::Hold, at(1000));
    assert!(!held.lapsed(at(2400)));
    assert!(held.lapsed(at(2500)));
    assert_eq!(held.release(), [Gesture::Scan(0x1D, true, false), Gesture::Scan(0x1E, false, false)]);
    assert!(held.is_empty() && held.due(at(9000)).is_none() && !held.lapsed(at(9000)));
}

#[test]
fn only_what_is_pressed_is_confirmed() {
    let (now, (identity, secret)) = (Instant::now(), Identity::generate().unwrap());
    let (_, mut signer) = start(Mode::Window, now, &[identity.public()], &secret);
    assert!(signer.hold().is_none());
    signer.sign(LETTER);
    assert!(signer.hold().is_some());
    signer.sign(Gesture::Scan(0x1E, false, false));
    assert!(signer.hold().is_none());
}
