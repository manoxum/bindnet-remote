//! De quem é cada tecla, com as mensagens verdadeiras do Windows.
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP};

use super::*;
use crate::screen::win::show::notes::ask::hand::keys::{Stroke, Typed};

const HELD: isize = 1 << 30;

fn types(ask: &mut Ask, message: u32, second: isize, plain: bool, now: Instant) -> Typed {
    ask.typed(Key::Enter, Stroke::of(message, second).unwrap(), plain, true, now)
}

#[test]
fn the_same_keys_with_alt_down_are_understood() {
    assert_eq!([WM_KEYDOWN, WM_SYSKEYDOWN].map(|message| Stroke::of(message, 0)), [Some(Stroke::Down); 2]);
    assert_eq!([WM_KEYDOWN, WM_SYSKEYDOWN].map(|message| Stroke::of(message, HELD)), [Some(Stroke::Held); 2]);
    assert_eq!([WM_KEYUP, WM_SYSKEYUP].map(|message| Stroke::of(message, HELD)), [Some(Stroke::Up); 2]);
    assert_eq!(Stroke::of(WM_CHAR, 0), None);
}

/// Enter no pedido, Alt, e só depois se larga o Enter.
#[test]
fn letting_go_with_alt_down_leaves_nothing_behind() {
    let now = Instant::now();
    let mut ask = armed(now);
    assert_eq!(types(&mut ask, WM_KEYDOWN, 0, true, at(now, 1000)), Typed::Ours(None));
    assert_eq!(types(&mut ask, WM_SYSKEYDOWN, HELD, false, at(now, 1100)), Typed::Ours(None));
    assert_eq!(types(&mut ask, WM_SYSKEYUP, HELD, false, at(now, 1200)), Typed::Ours(None), "e não responde");
    ask.take(Pane::Gone, at(now, 1300));
    assert_eq!(types(&mut ask, WM_KEYDOWN, 0, true, at(now, 2000)), Typed::Theirs);
    assert_eq!(types(&mut ask, WM_KEYUP, HELD, true, at(now, 2100)), Typed::Theirs);
}

/// Mesmo que um largar se perca, o premir seguinte é inteiro do outro computador.
#[test]
fn a_lost_release_does_not_take_the_next_one() {
    let now = Instant::now();
    let mut ask = armed(now);
    types(&mut ask, WM_KEYDOWN, 0, true, at(now, 1000));
    ask.take(Pane::Gone, at(now, 1100));
    assert_eq!(types(&mut ask, WM_KEYDOWN, HELD, true, at(now, 1200)), Typed::Ours(None));
    for (message, second) in [(WM_KEYDOWN, 0), (WM_KEYDOWN, HELD), (WM_KEYUP, HELD)] {
        assert_eq!(types(&mut ask, message, second, true, at(now, 2000)), Typed::Theirs);
    }
}

#[test]
fn covered_or_pressed_before_it_is_not_ours() {
    let now = Instant::now();
    let mut ask = armed(now);
    assert_eq!(ask.typed(Key::Enter, Stroke::Down, true, false, at(now, 1000)), Typed::Theirs, "tapado pela contagem");
    assert_eq!(types(&mut ask, WM_KEYDOWN, HELD, true, at(now, 1100)), Typed::Theirs);
    assert_eq!(types(&mut ask, WM_KEYUP, HELD, true, at(now, 1200)), Typed::Theirs);
    assert_eq!(ask.typed(Key::Escape, Stroke::Down, true, true, at(now, 2000)), Typed::Ours(None));
    assert_eq!(ask.typed(Key::Escape, Stroke::Held, true, true, at(now, 5000)), Typed::Leave);
}
