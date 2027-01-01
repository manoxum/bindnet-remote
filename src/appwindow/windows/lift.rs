//! A janela arrastada até uma borda por onde atravessa como esqueleto: avisa-se o centro uma vez, e
//! ele cancela o arrasto de cá (o Windows repõe a janela onde estava).
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, GetWindowTextW, IsWindow};

use super::watch::{MOVING, bit, tell};
use super::{Moved, window};
use crate::appwindow::log::note;
use crate::appwindow::system::Skeleton;
use crate::wire::frames::Side;

/// Lados por onde uma janela atravessa como esqueleto, um bit por lado.
static SIDES: AtomicU8 = AtomicU8::new(0);
/// Este arrasto já avisou.
static TOLD: AtomicBool = AtomicBool::new(false);

pub fn lifts(sides: impl IntoIterator<Item = Side>) {
    SIDES.store(sides.into_iter().fold(0, |all, side| all | bit(side)), Ordering::Relaxed);
}

pub(super) fn fresh() {
    TOLD.store(false, Ordering::Relaxed);
}

/// Este arrasto nunca avisa.
pub(super) fn silence() {
    TOLD.store(true, Ordering::Relaxed);
}

/// Chamado pelo gancho do rato: só leituras e um envio sem espera.
pub(super) fn pushed(window: isize, side: Side, injected: bool) {
    if SIDES.load(Ordering::Relaxed) & bit(side) != 0 && !TOLD.swap(true, Ordering::Relaxed) && !window::out_of_reach(window as HWND) {
        tell(Moved::Pushed { window, side, injected });
    }
}

/// O centro aceitou: o arrasto deixa de ser o de uma janela largada e o Escape cancela-o.
pub fn lift_cancel(_window: isize) {
    MOVING.store(0, Ordering::Relaxed);
    crate::dropzone::cancel_drag();
}

/// Largada de volta em casa: a janela vai para onde está o ponteiro, agarrada pela barra de título.
pub fn put(handle: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos};
    let hwnd = handle as HWND;
    let mut area = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: perguntas para memória nossa; mover uma janela que já não exista falha sem mais.
    unsafe {
        if IsWindow(hwnd) == 0 || GetWindowRect(hwnd, &mut area) == 0 || GetCursorPos(&mut at) == 0 {
            return;
        }
        SetWindowPos(hwnd, std::ptr::null_mut(), at.x - (area.right - area.left) / 2, at.y - 16, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
}

pub fn skeleton(handle: isize) -> Option<Skeleton> {
    let hwnd = handle as HWND;
    let mut area = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: perguntas sobre uma janela, para memória nossa.
    if unsafe { IsWindow(hwnd) == 0 || GetWindowRect(hwnd, &mut area) == 0 } {
        return None;
    }
    let mut middle = POINT { x: (area.left + area.right) / 2, y: (area.top + area.bottom) / 2 };
    let screen = window::screen_at((middle.x.into(), middle.y.into())).or_else(|| {
        // SAFETY: `middle` é nosso.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut middle) };
        window::screen_at((middle.x.into(), middle.y.into()))
    })?;
    let part = |side: i32, whole: f64| (f64::from(side.max(0)) * 1000.0 / whole.max(1.0)).clamp(1.0, 1000.0) as u16;
    let mut title = [0u16; 81];
    // SAFETY: o sistema escreve no máximo o tamanho dado.
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    let size = (part(area.right - area.left, screen.width), part(area.bottom - area.top, screen.height));
    Some(Skeleton { size, title: String::from_utf16_lossy(&title[..length]) })
}

/// Largado o esqueleto: a janela, que ficou no sítio, é apanhada como uma largada na borda.
pub fn fetch(window: isize) -> Option<Moved> {
    if window::out_of_reach(window as HWND) {
        note("janela de administrador: não passa");
        window::warn_elevated();
        return None;
    }
    Some(Moved::Dropped { window, sides: vec![], injected: false })
}
