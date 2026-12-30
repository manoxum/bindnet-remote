//! Os botões do rato como estão de facto (ver `input::edge::buttons`). Do gancho: só átomos.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input::edge::buttons::Buttons;

static SEEN: Buttons = Buttons::new();
const LEFT: u8 = 1;
const RIGHT: u8 = 2;

/// Cada botão visto pelo gancho, físico ou injetado. O gancho e o sistema falam do botão físico.
pub fn saw(message: u32, swallowed: bool) {
    let (bit, down) = match message {
        WM_LBUTTONDOWN | WM_LBUTTONUP => (LEFT, message == WM_LBUTTONDOWN),
        WM_RBUTTONDOWN | WM_RBUTTONUP => (RIGHT, message == WM_RBUTTONDOWN),
        _ => return,
    };
    if SEEN.seen(bit, down, swallowed) {
        // Fora do gancho: injetar de dentro dele voltava a chamá-lo.
        std::thread::spawn(move || release(if bit == LEFT { MOUSEEVENTF_LEFTUP } else { MOUSEEVENTF_RIGHTUP }));
    }
}

fn release(flags: u32) {
    let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
    // SAFETY: uma entrada nossa, com o tamanho dito.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn down(key: u16, bit: u8) -> bool {
    // SAFETY: só uma pergunta.
    SEEN.down(bit, unsafe { GetAsyncKeyState(key.into()) } < 0)
}

/// Qualquer um dos dois (podem estar trocados).
pub fn any_down() -> bool {
    down(VK_LBUTTON, LEFT) || down(VK_RBUTTON, RIGHT)
}

/// O «premido» vem de um botão que o gancho viu descer.
pub fn witnessed() -> bool {
    SEEN.witnessed()
}

/// O principal: o esquerdo ou, com os botões trocados, o direito do aparelho.
pub fn primary_down() -> bool {
    // SAFETY: só uma pergunta.
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { down(VK_RBUTTON, RIGHT) } else { down(VK_LBUTTON, LEFT) }
}
