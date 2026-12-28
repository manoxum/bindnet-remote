//! As estruturas do SendInput.
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{Result, ensure};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// A última vez que o Windows recusou um gesto.
pub(super) static REFUSED: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) fn button(code: u16, down: bool) -> INPUT {
    let (flag, data) = match (code, down) {
        (272, true) => (MOUSEEVENTF_LEFTDOWN, 0),
        (272, false) => (MOUSEEVENTF_LEFTUP, 0),
        (273, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        (273, false) => (MOUSEEVENTF_RIGHTUP, 0),
        (274, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        (274, false) => (MOUSEEVENTF_MIDDLEUP, 0),
        (_, true) => (MOUSEEVENTF_XDOWN, i32::from(code != 275) + 1),
        (_, false) => (MOUSEEVENTF_XUP, i32::from(code != 275) + 1),
    };
    mouse(0, 0, data, flag)
}

pub(super) fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

pub(super) fn key(scan: u16, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

pub(super) fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if (sent as usize) < inputs.len() {
        *REFUSED.lock().unwrap() = Some(Instant::now());
    }
    ensure!(sent as usize == inputs.len(), "o Windows recusou (ecrã bloqueado ou janela de administrador)");
    Ok(())
}
