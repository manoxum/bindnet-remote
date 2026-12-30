use super::*;
use crate::wire::frames::{Side, code, codes, enter};

const GOOD: Gate = Gate { controls_me: true, screen: true, shows_windows: true };
const HERE: [u8; 4] = [0, 0, 0xff, 0xff];
/// O HELD só de teclas, que se pode aplicar.
const APPLY_KEYS: Route = Route::Window(7, Gesture::Held);

fn shared() -> Origin {
    let mut origin = Origin::default();
    origin.start("a", 7, GOOD);
    origin
}

#[test]
fn needs_the_agreement_and_takes_one_window() {
    let mut origin = Origin::default();
    for gate in [Gate { controls_me: false, ..GOOD }, Gate { screen: false, ..GOOD }, Gate { shows_windows: false, ..GOOD }] {
        assert!(!origin.start("a", 7, gate));
    }
    assert!(!origin.start("a", 0, GOOD));
    assert!(origin.start("a", 7, GOOD));
    assert!(!origin.start("b", 8, GOOD));
    assert_eq!((origin.end("b"), origin.lost(9)), (false, None));
    assert_eq!(origin.lost(7).as_deref(), Some("a"));
    // Acabada aqui, o visor dele ainda aberto não passa a mexer no ecrã inteiro.
    assert_eq!(origin.window_of("a"), Some(None));
    assert_eq!(origin.route("a", POINTER, &HERE, GOOD), Route::Drop);
    assert_eq!(origin.route("a", KEY, &code(30, true), GOOD), Route::Drop);
    assert!(origin.end("a"));
    assert_eq!(origin.route("a", POINTER, &HERE, GOOD), Route::Screen);
}

#[test]
fn only_entering_or_moving_by_the_edge_goes_back_to_the_screen() {
    let mut origin = shared();
    let key = code(30, true);
    // Antes do primeiro apontar já é da janela: nada vai parar ao ecrã inteiro.
    assert_eq!(origin.route("a", KEY, &key, GOOD), Route::Window(7, Gesture::Key(30, true)));
    assert_eq!(origin.route("a", POINTER, &HERE, GOOD), Route::Window(7, Gesture::Point(0.0, 1.0)));
    assert_eq!(origin.route("a", HELD, &codes([30]), GOOD), APPLY_KEYS);
    assert_eq!(origin.route("a", KEY, &key, GOOD), Route::Window(7, Gesture::Key(30, true)));
    assert_eq!(origin.route("b", POINTER, &HERE, GOOD), Route::Screen);
    assert_eq!(origin.route("a", ENTER, &enter(Side::Left, 0, None), GOOD), Route::Screen);
    assert_eq!(origin.route("a", KEY, &key, GOOD), Route::Screen);
    assert_eq!(origin.route("a", POINTER, &HERE, GOOD), Route::Window(7, Gesture::Point(0.0, 1.0)));
    assert_eq!(origin.route("a", MOTION, &[0; 8], GOOD), Route::Screen);
}

#[test]
fn keys_that_leave_the_window_never_pass() {
    let mut origin = shared();
    assert_eq!(origin.route("a", KEY, &code(125, true), GOOD), Route::Drop);
    assert_eq!(origin.route("a", HELD, &codes([125]), GOOD), Route::Drop);
    // A ordem do HELD não interessa: Tab com Alt é recusado.
    assert_eq!(origin.route("a", HELD, &codes([15, 56]), GOOD), Route::Drop);
    // O Alt que veio num HELD conta para a tecla seguinte.
    assert_eq!(origin.route("a", HELD, &codes([56]), GOOD), APPLY_KEYS);
    assert_eq!(origin.route("a", KEY, &code(15, true), GOOD), Route::Drop);
    assert_eq!(origin.route("a", HELD, &codes([]), GOOD), Route::Screen);
    assert_eq!(origin.route("a", KEY, &code(15, true), GOOD), Route::Window(7, Gesture::Key(15, true)));
    assert_eq!(origin.route("a", TEXT, b"ola", GOOD), Route::Drop);
    // Com um botão premido no meio, só com o ponteiro sobre a janela.
    assert_eq!(origin.route("a", HELD, &codes([30, 272]), GOOD), Route::Window(7, Gesture::Scroll(0, 0)));
}

#[test]
fn revoked_or_broken_input_does_nothing() {
    let mut origin = shared();
    assert_eq!(origin.route("a", POINTER, &[1], GOOD), Route::Drop);
    assert_eq!(origin.route("a", POINTER, &HERE, Gate { controls_me: false, ..GOOD }), Route::Drop);
    assert_eq!(origin.route("a", BUTTON, &[], GOOD), Route::Drop);
}
