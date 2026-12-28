//! Sem nenhum rato ligado o Windows esconde o cursor, mesmo com o ponteiro a mexer. As Teclas
//! do Rato fazem-no contar um rato: ligam-se só em memória (um novo início de sessão repõe) e
//! voltam ao que eram quando deixa de haver quem controle.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::UI::Accessibility::MOUSEKEYS;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_MOUSEPRESENT, SPI_GETMOUSEKEYS, SPI_SETMOUSEKEYS, SystemParametersInfoW};

/// Não vêm no `windows-sys`.
const MKF_MOUSEKEYSON: u32 = 0x1;
const MKF_AVAILABLE: u32 = 0x2;

#[derive(Default)]
pub struct Cursor {
    before: Mutex<Option<MOUSEKEYS>>,
    /// Uma tentativa por sessão: se não resultar, os movimentos não pagam mais por isso.
    tried: AtomicBool,
}

impl Cursor {
    /// Antes de cada movimento: com um rato à vista não custa mais do que uma pergunta.
    pub fn show(&self) {
        if unsafe { GetSystemMetrics(SM_MOUSEPRESENT) } != 0 || self.tried.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut before = self.before.lock().unwrap();
        let mut now = empty();
        if !apply(SPI_GETMOUSEKEYS, &mut now) {
            return;
        }
        let mut wanted = now;
        wanted.dwFlags |= MKF_MOUSEKEYSON | MKF_AVAILABLE;
        if apply(SPI_SETMOUSEKEYS, &mut wanted) {
            before.get_or_insert(now);
        }
    }

    pub fn restore(&self) {
        self.tried.store(false, Ordering::Relaxed);
        if let Some(mut before) = self.before.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            apply(SPI_SETMOUSEKEYS, &mut before);
        }
    }
}

fn empty() -> MOUSEKEYS {
    MOUSEKEYS { cbSize: size_of::<MOUSEKEYS>() as u32, dwFlags: 0, iMaxSpeed: 0, iTimeToMaxSpeed: 0, iCtrlSpeed: 0, dwReserved1: 0, dwReserved2: 0 }
}

/// Sem gravar no registo (último argumento a zero).
fn apply(action: u32, keys: &mut MOUSEKEYS) -> bool {
    unsafe { SystemParametersInfoW(action, keys.cbSize, (keys as *mut MOUSEKEYS).cast(), 0) != 0 }
}
