//! As janelas de administrador e o bloqueio: o teclado inteiro, mas o que serve para um modo não serve noutro.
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

/// O agente é o adversário: um gesto assinado para um modo não entra na sessão de outro, nem que ele
/// troque a marca do desafio.
#[test]
fn a_gesture_of_one_mode_never_serves_another() {
    let (now, (identity, secret)) = (Instant::now(), Identity::generate().unwrap());
    let (key, later) = (identity.public(), now + Duration::from_secs(1));
    let modes = [(Mode::Prompt, 1), (Mode::Window, 3), (Mode::Lock, 4)];
    for (real, _) in modes {
        for (fooled, mark) in modes.into_iter().filter(|(mode, _)| *mode != real) {
            let (mut helper, mut challenge) = Helper::start(real, vec![key], now).unwrap();
            challenge[0] = mark;
            let mut signer = Signer::answer(Identity::load(&secret).unwrap(), &challenge).unwrap();
            let click = signer.sign(Gesture::Button(0, true));
            assert_eq!(helper.gesture(&click, later), Err(Refused::Signature), "{fooled:?} em {real:?}");
            assert!(signed_by(fooled, &[key], &click) && !signed_by(real, &[key], &click));
        }
    }
}

#[test]
fn a_lock_session_takes_the_whole_keyboard_and_asks_to_be_held() {
    let (now, (identity, secret)) = (Instant::now(), Identity::generate().unwrap());
    let later = now + Mode::Lock.grace();
    let (mut lock, mut signer) = start(Mode::Lock, now, &[identity.public()], &secret);
    assert_eq!(lock.gesture(&signer.sign(LETTER), now), Err(Refused::TooSoon));
    assert_eq!(lock.gesture(&signer.sign(LETTER), later), Ok(LETTER));
    let hold = signer.hold().expect("há uma tecla premida");
    assert_eq!(lock.gesture(&hold, later), Ok(Gesture::Hold));
    assert_eq!(lock.gesture(&signer.sign(Gesture::Key(Key::Enter, true)), later), Err(Refused::Mode));
    assert_eq!(lock.gesture(&signer.sign(LETTER), later + Mode::Lock.life()), Err(Refused::Expired));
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
