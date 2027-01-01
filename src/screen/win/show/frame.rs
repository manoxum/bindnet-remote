//! Criar a janela sem moldura e atender as mensagens dela.
use std::sync::mpsc::Receiver;
use std::time::Duration;

use anyhow::Result;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::pin::Pin;

/// A janela, ainda escondida, a cobrir o monitor.
pub fn create(title: &str, pin: &Pin, proc: WNDPROC) -> Result<HWND> {
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let (x, y, width, height) = pin.area();
    // SAFETY: a classe e a janela são deste fio, que atende as mensagens até ao fim.
    unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.lpfnWndProc = proc;
        class.lpszClassName = w!("BindnetProjection");
        class.hbrBackground = GetStockObject(BLACK_BRUSH);
        RegisterClassW(&class);
        let none = std::ptr::null_mut();
        let window = CreateWindowExW(pin.style(), class.lpszClassName, title.as_ptr(), WS_POPUP, x, y, width, height, none, none, none, std::ptr::null());
        anyhow::ensure!(!window.is_null(), "o Windows não criou a janela: {}", std::io::Error::last_os_error());
        Ok(window)
    }
}

/// Espera por um fio sem deixar de atender a janela, que ele pode estar a usar.
pub fn attend<T>(from: &Receiver<T>) -> Option<T> {
    loop {
        match from.recv_timeout(Duration::from_millis(5)) {
            Ok(found) => return Some(found),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => pump(),
        }
    }
}

pub fn pump() {
    // SAFETY: mensagens deste fio, numa estrutura local.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

/// Até a janela acabar.
pub fn attend_all() {
    // SAFETY: mensagens deste fio, numa estrutura local.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}
