//! `SendInput` na secretária onde o ajudante corre. Guarda o que ficou premido, para o largar.
use std::sync::atomic::{AtomicU8, Ordering};

use bindnet_uac::{Gesture, Key};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// Um bit por botão (0 a 2) e por tecla (3 a 5).
static HELD: AtomicU8 = AtomicU8::new(0);

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn key(key: Key, down: bool) -> INPUT {
    let scan = match key {
        Key::Enter => 0x1C,
        Key::Escape => 0x01,
        Key::Tab => 0x0F,
    };
    let flags = KEYEVENTF_SCANCODE | if down { 0 } else { KEYEVENTF_KEYUP };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn button(button: u8, down: bool) -> INPUT {
    let flags = match (button, down) {
        (0, true) => MOUSEEVENTF_LEFTDOWN,
        (0, false) => MOUSEEVENTF_LEFTUP,
        (1, true) => MOUSEEVENTF_RIGHTDOWN,
        (1, false) => MOUSEEVENTF_RIGHTUP,
        (_, true) => MOUSEEVENTF_MIDDLEDOWN,
        (_, false) => MOUSEEVENTF_MIDDLEUP,
    };
    mouse(0, 0, 0, flags)
}

fn send(inputs: &[INPUT]) {
    // SAFETY: o número e o tamanho declarados são os das estruturas.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
}

fn hold(bit: u8, down: bool) {
    if down {
        HELD.fetch_or(1 << bit, Ordering::SeqCst);
    } else {
        HELD.fetch_and(!(1 << bit), Ordering::SeqCst);
    }
}

pub fn act(gesture: Gesture) {
    match gesture {
        Gesture::Move(x, y) => send(&[mouse(x.into(), y.into(), 0, MOUSEEVENTF_MOVE)]),
        Gesture::Button(which, down) => {
            hold(which, down);
            send(&[button(which, down)]);
        }
        // Aqui a roda positiva sobe.
        Gesture::Wheel(x, y) => send(&[mouse(0, 0, -i32::from(y), MOUSEEVENTF_WHEEL), mouse(0, 0, x.into(), MOUSEEVENTF_HWHEEL)]),
        Gesture::Key(which, down) => {
            hold(3 + which as u8, down);
            send(&[key(which, down)]);
        }
    }
}

/// Nada fica premido quando o ajudante sai.
pub fn release() {
    let held = HELD.swap(0, Ordering::SeqCst);
    for bit in (0..6).filter(|bit| held & (1 << bit) != 0) {
        match bit {
            0..=2 => send(&[button(bit, false)]),
            3 => send(&[key(Key::Enter, false)]),
            4 => send(&[key(Key::Escape, false)]),
            _ => send(&[key(Key::Tab, false)]),
        }
    }
}
