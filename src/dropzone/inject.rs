//! Os dois gestos que o lado de quem leva o arrasto dá a si próprio.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput,
    VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetSystemMetrics, SM_SWAPBUTTON};

use crate::wire::frames::Side;

fn send(input: INPUT) {
    // SAFETY: um gesto nosso, do tamanho dito. Devolve 0 se o sistema o recusar.
    if unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) } == 0 {
        crate::appwindow::log::note_as("atravessar ficheiros", "o Windows recusou o gesto injetado (janela de administrador à frente?)");
    }
}

/// Um Escape: o programa que começou o arrasto cancela-o, ainda com o botão premido.
pub fn cancel_drag() {
    crate::appwindow::windows::portal::swallow();
    // O Escape vai para a janela à frente: se o arrasto não sair, esta linha diz qual era.
    crate::appwindow::log::note_as("atravessar ficheiros", &format!("Escape para cancelar o arrasto; à frente: {}", front()));
    for flags in [0, KEYEVENTF_KEYUP] {
        let ki = KEYBDINPUT { wVk: VK_ESCAPE, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    }
}

/// A classe da janela à frente (nunca o título).
fn front() -> String {
    let mut name = [0u16; 64];
    // SAFETY: o tamanho dito é o do texto nosso.
    let length = unsafe { GetClassNameW(GetForegroundWindow(), name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

/// Um píxel para dentro e de volta: o arrasto torna a perguntar quem está debaixo do ponteiro.
pub fn nudge(side: Side) {
    let (dx, dy) = match side {
        Side::Left => (1, 0),
        Side::Right => (-1, 0),
        Side::Top => (0, 1),
        Side::Bottom => (0, -1),
    };
    for (dx, dy) in [(dx, dy), (-dx, -dy)] {
        let mi = MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
        send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
    }
}

/// O largar foi para o outro computador; o daqui ainda julga o botão premido.
pub fn released() {
    // SAFETY: só uma pergunta.
    let up = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP };
    let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: up, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}
