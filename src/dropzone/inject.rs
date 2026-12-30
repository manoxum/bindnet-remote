//! Os dois gestos que o lado de quem leva o arrasto dá a si próprio.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

fn send(input: INPUT) {
    // SAFETY: um gesto nosso, do tamanho dito. Devolve 0 se o sistema o recusar.
    if unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) } == 0 {
        crate::appwindow::log::note_as("atravessar ficheiros", "o Windows recusou o gesto injetado (janela de administrador à frente?)");
    }
}

/// Um Escape: o programa que começou o arrasto cancela-o, ainda com o botão premido.
pub fn cancel_drag() {
    crate::appwindow::windows::portal::swallow();
    for flags in [0, KEYEVENTF_KEYUP] {
        let ki = KEYBDINPUT { wVk: VK_ESCAPE, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    }
}

/// O largar foi para o outro computador; o daqui ainda julga o botão premido.
pub fn released() {
    // SAFETY: só uma pergunta.
    let up = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP };
    let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: up, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}
