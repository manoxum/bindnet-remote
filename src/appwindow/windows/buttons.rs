//! Os botões do rato como estão de facto (ver `input::edge::buttons`). Do gancho: só átomos.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input::edge::buttons::Buttons;

static SEEN: Buttons = Buttons::new();
/// Para o registo: os movimentos vistos, quantos havia ao abrir a faixa, e a janela dela.
static MOVES: AtomicU32 = AtomicU32::new(0);
static MARK: AtomicU32 = AtomicU32::new(0);
static STRIP: AtomicUsize = AtomicUsize::new(0);
const LEFT: u8 = 1;
const RIGHT: u8 = 2;

/// Cada botão visto pelo gancho, físico ou injetado. O gancho e o sistema falam do botão físico.
pub fn saw(message: u32, swallowed: bool) {
    if message == WM_MOUSEMOVE {
        MOVES.fetch_add(1, Ordering::Relaxed);
        return;
    }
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

pub fn strip_opened(strip: HWND) {
    STRIP.store(strip as usize, Ordering::Relaxed);
    MARK.store(MOVES.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// O rato tal como o gancho o viu desde que a última faixa abriu.
pub fn state() -> String {
    let moves = MOVES.load(Ordering::Relaxed).wrapping_sub(MARK.load(Ordering::Relaxed));
    let button = if primary_down() { "premido" } else { "solto" };
    let seen = if witnessed() { "visto descer" } else { "não visto descer" };
    format!("{moves} movimentos desde que a faixa abriu; botão principal {button} ({seen} pelo gancho)")
}

/// O que está nesse ponto: o nosso papel ou a classe da janela, nunca o título.
pub fn describe((x, y): (i32, i32)) -> String {
    let mut class = [0u16; 64];
    // SAFETY: perguntas, com o texto do tamanho dito.
    let (window, length) = unsafe {
        let window = WindowFromPoint(POINT { x, y });
        (window, GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize)
    };
    if window as usize == STRIP.load(Ordering::Relaxed) && !window.is_null() {
        return "a faixa de ficheiros".into();
    }
    format!("uma janela «{}»", String::from_utf16_lossy(&class[..length]))
}

/// Porque é que o clique na janela própria falhou; só classes e papéis, nunca títulos nem caminhos.
pub fn missed(ours: bool, at: (i32, i32), now: (i32, i32)) -> String {
    let (why, at) = if ours { ("o clique injetado não chegou", now) } else { ("a janela própria não ficou debaixo do ponteiro", at) };
    format!("{why}; no ponto: {}; {}", describe(at), state())
}
