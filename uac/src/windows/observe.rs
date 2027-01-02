//! O que o Windows diz do momento: há UAC? A sessão está desbloqueada? Na dúvida, não.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bindnet_uac::Desktop;
use windows_sys::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME};

mod aim;
mod asking;
mod consent;
mod held;
mod lock;
mod request;
mod window;

pub use aim::aimed;
pub use asking::asks;
pub use consent::consent;
pub use held::Held;
pub use lock::{lock_screen, lock_screen_now, locked, still_locked};
pub use request::{Place, Target, owns};
pub use window::{administrator, dragging, true_pixels};

use super::system::from_wide;

/// O estado de bloqueio que o Windows dá para a sessão; `None` se não o diz.
fn session_flags(session: u32) -> Option<i32> {
    let (mut data, mut size) = (std::ptr::null_mut(), 0);
    // SAFETY: o Windows devolve a memória, que se liberta depois de lida.
    unsafe {
        if WTSQuerySessionInformationW(std::ptr::null_mut(), session, WTSSessionInfoEx, &mut data, &mut size) == 0 {
            return None;
        }
        let about = data.cast::<WTSINFOEXW>();
        let known = size as usize >= size_of::<WTSINFOEXW>() && (*about).Level == 1;
        let flags = known.then(|| (*about).Data.WTSInfoExLevel1.SessionFlags);
        WTSFreeMemory(data.cast());
        flags
    }
}

pub fn unlocked(session: u32) -> bool {
    // 1 é WTS_SESSIONSTATE_UNLOCK.
    session_flags(session) == Some(1)
}

/// O mesmo, visto há menos de 50 ms: perguntá-lo a cada movimento do rato atrasava-o. O bloqueio muda
/// também a secretária, e essa confere-se sempre.
fn lately_unlocked(session: u32) -> bool {
    static SEEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *seen {
        Some((at, open)) if at.elapsed() < Duration::from_millis(50) => open,
        _ => {
            let open = unlocked(session);
            *seen = Some((Instant::now(), open));
            open
        }
    }
}

/// O nome da secretária que recebe os gestos.
fn receiving() -> String {
    let mut name = [0u16; 64];
    let mut needed = 0;
    // SAFETY: o tamanho declarado é o do tampão; a secretária fecha-se.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, 1);
        if desktop.is_null() {
            return String::new();
        }
        let read = GetUserObjectInformationW(desktop, UOI_NAME, name.as_mut_ptr().cast(), size_of_val(&name) as u32, &mut needed);
        CloseDesktop(desktop);
        if read != 0 { from_wide(&name) } else { String::new() }
    }
}

/// `prompt`: o `consent.exe` a que se responde, se for o caso.
pub fn desktop(session: u32, prompt: Option<u32>) -> Desktop {
    let name = receiving();
    Desktop {
        secure: name.eq_ignore_ascii_case("Winlogon"),
        ordinary: name.eq_ignore_ascii_case("Default"),
        consent: prompt.is_some() && consent(session) == prompt,
        unlocked: if prompt.is_some() { unlocked(session) } else { lately_unlocked(session) },
        // O bloqueio tem o seu próprio retrato (`lock_screen`).
        locked: false,
    }
}
