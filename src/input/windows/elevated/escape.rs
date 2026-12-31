//! Sair de uma janela de administrador com o rato de outro computador. Com ela em foco o Windows pode
//! ignorar o `SendInput`: o cursor põe-se por outra via e, antes de um clique numa janela comum,
//! pede-se o foco para ela. A janela de administrador continua sem receber nada nosso.
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, SetCursorPos, SetForegroundWindow, WindowFromPoint};

use super::above_us;
use crate::input::Barrier;

static WINDOW: AtomicBool = AtomicBool::new(false);

pub(super) fn noted(barrier: Barrier) {
    WINDOW.store(barrier == Barrier::Window, Ordering::Relaxed);
}

/// Põe o cursor em `x`, `y`, se for preciso. `true`: ficou posto por aqui.
pub(in super::super) fn follow(x: f64, y: f64) -> bool {
    // SAFETY: só números.
    WINDOW.load(Ordering::Relaxed) && unsafe { SetCursorPos(x as i32, y as i32) } != 0
}

/// Antes de premir um botão: a janela comum debaixo do cursor passa para a frente.
pub(in super::super) fn make_way() {
    if !WINDOW.load(Ordering::Relaxed) {
        return;
    }
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso; uma janela que entretanto saiu só faz falhar a chamada.
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let window = GetAncestor(WindowFromPoint(at), GA_ROOT);
        if !window.is_null() && !above_us(window) && SetForegroundWindow(window) == 0 {
            eprintln!("janela de administrador em foco: o Windows não deu o foco à janela clicada");
        }
    }
}
