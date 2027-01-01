use super::*;

fn steering(mark: u8) -> Steering {
    let identity = bindnet_uac::Identity::generate().unwrap().0;
    let challenge: Vec<u8> = [mark].into_iter().chain([0; 16]).collect();
    Steering::new(Signer::answer(identity, &challenge).unwrap())
}

#[test]
fn only_the_mouse_and_three_keys_reach_a_uac() {
    let mut uac = steering(1);
    assert_eq!(uac.gesture(MOTION, &frames::motion(3.4, -2.0)), Some(Gesture::Move(3, -2)));
    assert_eq!(uac.gesture(BUTTON, &frames::code(273, true)), Some(Gesture::Button(1, true)));
    assert_eq!(uac.gesture(KEY, &frames::code(1, false)), Some(Gesture::Key(Key::Escape, false)));
    assert_eq!(uac.gesture(KEY, &frames::code(30, true)), None);
    assert_eq!(uac.gesture(BUTTON, &frames::code(275, true)), None);
}

/// Um rato de 1000 Hz não enche a fila do ajudante, e nada do que andou se perde.
#[tokio::test(start_paused = true)]
async fn fast_moves_to_a_uac_are_joined() {
    let mut uac = steering(1);
    let (mut sent, mut moved) = (0, 0);
    let mut count = |gesture| {
        if let Some(Gesture::Move(x, _)) = gesture {
            (sent, moved) = (sent + 1, moved + i32::from(x));
        }
    };
    for _ in 0..240 {
        count(uac.gesture(MOTION, &frames::motion(1.5, 0.0)));
        tokio::time::advance(Duration::from_millis(1)).await;
    }
    assert!(uac.due().is_some());
    count(uac.moved());
    assert!(uac.due().is_none(), "nada mais à espera");
    assert!(sent <= 21, "{sent}");
    assert_eq!(moved, 360);
}

#[test]
fn an_admin_window_gets_the_keyboard_and_slow_moves() {
    let mut window = steering(3);
    assert_eq!(window.gesture(KEY, &frames::code(30, true)), Some(Gesture::Scan(30, false, true)));
    assert_eq!(window.gesture(KEY, &frames::code(103, true)), Some(Gesture::Scan(0x48, true, true)), "seta para cima");
    let moved: i32 = (0..10).map(|_| if let Some(Gesture::Move(x, _)) = window.gesture(MOTION, &frames::motion(0.5, 0.0)) { x.into() } else { 0 }).sum();
    assert_eq!(moved, 5, "meio píxel de cada vez não se perde");
}

#[test]
fn the_lock_screen_gets_the_keyboard_to_type_the_pin() {
    let mut lock = steering(4);
    assert_eq!(lock.gesture(KEY, &frames::code(2, true)), Some(Gesture::Scan(2, false, true)));
    assert_eq!(lock.gesture(KEY, &frames::code(28, true)), Some(Gesture::Scan(28, false, true)));
}
