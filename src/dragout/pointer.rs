//! O cursor e o botão principal injetados. O botão premido vive num valor que o larga ao sair, seja
//! como for que se saia.
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetCursorPos,
};

fn send(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> bool {
    let mouse = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: mouse } };
    // SAFETY: um gesto nosso, do tamanho dito. Devolve 0 se o sistema o recusar.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

pub fn position() -> (i32, i32) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

/// Repõe o cursor sem passar por gesto nenhum.
pub fn put_back((x, y): (i32, i32)) {
    // SAFETY: só muda o cursor.
    unsafe { SetCursorPos(x, y) };
}

/// Um movimento a sério (os arrastos do sistema só andam com gestos), em píxeis do ecrã virtual.
pub fn move_to((x, y): (i32, i32)) -> bool {
    // SAFETY: só perguntas.
    let (left, top, width, height) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    let scaled = |at: i32, from: i32, size: i32| ((i64::from(at - from) * 65535 + i64::from(size - 1) / 2) / i64::from((size - 1).max(1))) as i32;
    send(scaled(x, left, width), scaled(y, top, height), MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
}

/// O botão principal, que com os botões trocados é o direito do aparelho.
fn button(down: bool) -> bool {
    // SAFETY: só uma pergunta.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let flags = match (swapped, down) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    send(0, 0, flags)
}

pub fn release() {
    button(false);
}

/// Enquanto existir, o botão está premido.
pub struct Held(());

impl Held {
    pub fn press() -> Option<Held> {
        button(true).then_some(Held(()))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        release();
    }
}
