//! O que a faixa do Windows sabe do ecrã e da última que abriu.
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use windows::Win32::Foundation::POINTL;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::wire::frames::Side;

/// Quando fechou a última faixa em que nada entrou.
static UNUSED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn unused() -> MutexGuard<'static, Option<Instant>> {
    UNUSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Píxeis até ao extremo do ecrã virtual do lado da faixa; a barra de tarefas não conta.
pub fn from_edge(side: Side, area: [i32; 4], at: &POINTL) -> i32 {
    // SAFETY: só perguntas.
    let (left, top, width, height) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    match side {
        Side::Left => at.x - area[0].max(left),
        Side::Right => area[2].min(left + width) - 1 - at.x,
        Side::Top => at.y - area[1].max(top),
        Side::Bottom => area[3].min(top + height) - 1 - at.y,
    }
}

/// A faixa junto à borda do monitor onde está o cursor.
pub fn place(side: Side) -> RECT {
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut at = POINT { x: 0, y: 0 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: empty, rcWork: empty, dwFlags: 0 };
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        GetCursorPos(&mut at);
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    let mut area = info.rcWork;
    match side {
        Side::Left => area.right = area.left + 160,
        Side::Right => area.left = area.right - 160,
        Side::Top => area.bottom = area.top + 72,
        Side::Bottom => area.top = area.bottom - 72,
    }
    area
}
