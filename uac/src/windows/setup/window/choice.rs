//! As duas escolhas da janela. O UAC vem marcado, porque foi o que se pediu; o PIN nunca vem.
use bindnet_uac::Grant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColorBrush, SetBkMode, SetTextColor, TRANSPARENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::allow;
use super::template::{FAR, NEAR, UNLOCK, UNLOCK_RISK, VIEW, VIEW_RISK};

/// Âmbar escuro, que se lê no cinzento da janela; os bytes são azul, verde e vermelho.
const RISK: u32 = 0x00_00_45_8A;

pub fn mark(window: HWND, item: i32, on: bool) {
    // SAFETY: a janela é deste fio.
    unsafe { SendDlgItemMessageW(window, item, BM_SETCHECK, on.into(), 0) };
}

fn marked(window: HWND, item: i32) -> bool {
    // SAFETY: como acima.
    unsafe { SendDlgItemMessageW(window, item, BM_GETCHECK, 0, 0) == 1 }
}

pub fn start(window: HWND) {
    mark(window, VIEW, true);
    mark(window, NEAR, true);
    follow(window);
}

pub fn read(window: HWND) -> Grant {
    let view = marked(window, VIEW);
    Grant { view, far: view && marked(window, FAR), unlock: marked(window, UNLOCK), stopped: false }
}

/// O alcance e os avisos são só do que está marcado.
pub fn follow(window: HWND) {
    let (view, unlock) = (marked(window, VIEW), marked(window, UNLOCK));
    allow(window, NEAR, view);
    allow(window, FAR, view);
    for (risk, on) in [(VIEW_RISK, view), (UNLOCK_RISK, unlock)] {
        // SAFETY: como acima.
        unsafe { ShowWindow(GetDlgItem(window, risk), if on { SW_SHOW } else { SW_HIDE }) };
    }
}

pub fn colour(dc: WPARAM, item: LPARAM) -> isize {
    // SAFETY: o Windows dá o desenho e o controlo que vai pintar.
    unsafe {
        if ![VIEW_RISK, UNLOCK_RISK].contains(&GetDlgCtrlID(item as HWND)) {
            return 0;
        }
        SetTextColor(dc as _, RISK);
        SetBkMode(dc as _, TRANSPARENT as i32);
        GetSysColorBrush(COLOR_BTNFACE) as isize
    }
}
