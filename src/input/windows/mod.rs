//! Windows: ganchos de baixo nível para capturar e SendInput para injetar. Não pede
//! permissões, mas as janelas abertas como administrador não aceitam gestos deste programa.
mod capture;
mod cursor;
mod edge;
mod elevated;
mod events;
mod host;
mod monitors;
mod theme;
mod uac;

pub use capture::capture;
pub use capture::viewer_keys::show as take_system_keys;
pub use elevated::level as elevation;
pub use host::Host;
pub use monitors::{list as monitor_list, monitors};
pub use uac::enrol::carry as uac_enrol_carry;
pub use uac::retire::{listed as uac_listed, retire as uac_retire};
pub use uac::unlock::{forward as uac_unlock_forward, knows as uac_unlocks};
pub use uac::view::{close as uac_view_close, forward as uac_view_forward};
pub use uac::{allows as uac_allows, close as uac_close, forward as uac_forward, knows as uac_knows, knows_view as uac_knows_view};

use std::time::Duration;

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

use super::edge::Area;
pub use super::single::{Extension, apply_layout};

/// Todos os ecrãs, em píxeis.
fn desktop() -> Area {
    let [x, y, width, height] =
        [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|what| f64::from(unsafe { GetSystemMetrics(what) }));
    Area { x, y, width, height }
}

/// Há quanto tempo ninguém mexe no computador; o relógio anda de 16 em 16 ms.
#[derive(Default)]
pub struct Idle;

impl Idle {
    pub async fn read(&mut self) -> Option<Duration> {
        if let Some(quiet) = capture::hand::quiet() {
            return Some(quiet);
        }
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        (unsafe { GetLastInputInfo(&mut last) } != 0).then(|| Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(last.dwTime).into()))
    }
}

pub async fn screen_size() -> Option<(u32, u32)> {
    let area = desktop();
    Some((area.width as u32, area.height as u32))
}
