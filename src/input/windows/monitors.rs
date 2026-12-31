//! Os monitores deste computador, pela ordem do sistema.
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CYSCREEN};
use windows_sys::core::BOOL;

use crate::input::edge::Area;
use crate::wire::messages::Monitor;

pub async fn monitors() -> Vec<Monitor> {
    list()
}

pub fn list() -> Vec<Monitor> {
    let mut found: Vec<Monitor> = vec![];
    // SAFETY: `one` só é chamada durante esta chamada, com o endereço de `found`.
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(one), &raw mut found as LPARAM) };
    found
}

pub fn area(monitor: &Monitor) -> Area {
    Area { x: monitor.x.into(), y: monitor.y.into(), width: monitor.width.into(), height: monitor.height.into() }
}

unsafe extern "system" fn one(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
    // SAFETY: é o endereço dado por `list`, que ainda está à espera, e o tamanho vai no pedido.
    unsafe {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) != 0 {
            let RECT { left, top, right, bottom } = info.monitorInfo.rcMonitor;
            let end = info.szDevice.iter().position(|&unit| unit == 0).unwrap_or(info.szDevice.len());
            (*(found as *mut Vec<Monitor>)).push(Monitor {
                // «\\.\DISPLAY1»: fica só o que distingue.
                name: String::from_utf16_lossy(&info.szDevice[..end]).trim_start_matches(r"\\.\").into(),
                x: left,
                y: top,
                width: (right - left) as u32,
                height: (bottom - top) as u32,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
    }
    1
}

/// O tamanho do ecrã principal.
pub(super) fn main_screen() -> (f64, f64) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN).into(), GetSystemMetrics(SM_CYSCREEN).into()) }
}
