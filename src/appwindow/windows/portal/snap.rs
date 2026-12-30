//! Na porta, a janela é para passar: o «encostar» do Windows (Aero Snap) desliga-se só enquanto o
//! ponteiro lá está, sem gravar nada no perfil (volta sozinho ao terminar a sessão).
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDOCKMOVING, SPI_SETDOCKMOVING, SystemParametersInfoW};

static OFF: AtomicBool = AtomicBool::new(false);

pub fn off() {
    let mut on = 0i32;
    // SAFETY: o que se escreve é nosso; o valor vai no próprio ponteiro, como a função pede.
    unsafe {
        if !OFF.load(Ordering::Relaxed) && SystemParametersInfoW(SPI_GETDOCKMOVING, 0, (&raw mut on).cast(), 0) != 0 && on != 0 {
            OFF.store(SystemParametersInfoW(SPI_SETDOCKMOVING, 0, std::ptr::null_mut(), 0) != 0, Ordering::Relaxed);
        }
    }
}

pub fn restore() {
    if OFF.swap(false, Ordering::Relaxed) {
        // SAFETY: repõe o que estava (ligado).
        unsafe { SystemParametersInfoW(SPI_SETDOCKMOVING, 0, std::ptr::without_provenance_mut(1), 0) };
    }
}
