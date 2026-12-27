//! Windows: ganchos de baixo nível para capturar e SendInput para injetar. Não pede
//! permissões, mas as janelas abertas como administrador não aceitam gestos deste programa.
mod capture;
mod host;
mod monitors;

pub use capture::capture;
pub use host::Host;
pub use monitors::monitors;

use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

use super::edge::Area;
pub use super::single::{Extension, apply_layout};

/// Todos os ecrãs, em píxeis.
fn desktop() -> Area {
    let [x, y, width, height] =
        [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|what| f64::from(unsafe { GetSystemMetrics(what) }));
    Area { x, y, width, height }
}

pub async fn screen_size() -> Option<(u32, u32)> {
    let area = desktop();
    Some((area.width as u32, area.height as u32))
}
