//! O gancho do teclado: com o rato fora, as teclas vão para o outro nó.
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP};

use super::{NOW, SWALLOW};
use crate::input::{Input, keys};

pub(super) unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
    let typed = code >= 0 && event.flags & LLKHF_INJECTED == 0;
    if typed {
        super::hand::touched();
    }
    if typed
        && let Some(state) = NOW.lock().unwrap().as_ref().filter(|state| state.active)
    {
        if let Some(key) = keys::from_scan(event.scanCode as u16, event.flags & LLKHF_EXTENDED != 0) {
            let _ = state.inputs.send(Input::Key(key, event.flags & LLKHF_UP == 0));
        }
        return SWALLOW;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}
