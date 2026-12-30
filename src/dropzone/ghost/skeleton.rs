//! O esqueleto de uma janela que atravessa: o tamanho, proporcional ao ecrã, e onde foi largado.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Depois disto o visor que abrir já não é o deste esqueleto.
const SOON: Duration = Duration::from_secs(15);

static DROPPED: Mutex<Option<(i32, i32, Instant)>> = Mutex::new(None);

/// De milésimos do ecrã a píxeis do monitor onde está o ponteiro (como no GNOME).
pub(super) fn extent((wide, high): (u16, u16)) -> (i32, i32) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    let area = unsafe {
        GetCursorPos(&mut at);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcMonitor
    };
    let side = |part: u16, whole: i32| (i64::from(whole) * i64::from(part.min(900)) / 1000).max(160) as i32;
    (side(wide, area.right - area.left), side(high, area.bottom - area.top))
}

/// Largado: guarda o canto de cima do esqueleto.
pub(super) fn dropped(dx: i32, dy: i32) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    *DROPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((at.x + dx, (at.y + dy).max(0), Instant::now()));
}

pub fn placed() -> Option<(i32, i32)> {
    let dropped = DROPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    dropped.filter(|(.., at)| at.elapsed() < SOON).map(|(x, y, _)| (x, y))
}
