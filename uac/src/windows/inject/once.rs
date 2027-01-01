//! Um clique ou uma tecla de quem responde pela projeção: tudo numa só chamada, para nada se meter no meio.
use bindnet_uac::Key;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT;

use super::{aim, button, held, scan, send};

/// Ir ao ponto do ecrã, premir e largar.
pub fn click(x: i32, y: i32) -> bool {
    once(&[aim(x.into(), y.into()), button(0, true), button(0, false)])
}

pub fn press(key: Key) -> bool {
    let code = match key {
        Key::Enter => 0x1C,
        Key::Escape => 0x01,
        Key::Tab => 0x0F,
    };
    once(&[scan(code, false, true), scan(code, false, false)])
}

/// Com alguma coisa premida pela borda não se carrega: um Alt ou um botão mudavam o sentido.
fn once(inputs: &[INPUT]) -> bool {
    let state = held();
    !state.1 && state.0.as_ref().is_none_or(|held| held.is_empty()) && send(inputs)
}
