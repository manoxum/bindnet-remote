//! As janelas da secretária da pessoa. Só o ajudante as vê: o serviço vive noutra sessão.
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint};

use crate::windows::system::Handle;

/// Há uma janela de administrador em foco ou debaixo do cursor.
pub fn administrator() -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso; uma janela que entretanto saiu dá só um processo desconhecido.
    unsafe { elevated(GetForegroundWindow()) || GetCursorPos(&mut at) != 0 && elevated(WindowFromPoint(at)) }
}

fn elevated(window: HWND) -> bool {
    // SAFETY: tampões nossos com o tamanho declarado; o que se abre fecha-se.
    unsafe {
        let mut pid = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut pid) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let (process, mut token) = (Handle(process), std::ptr::null_mut());
        if OpenProcessToken(process.0, TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let (token, mut elevation, mut size) = (Handle(token), TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
        GetTokenInformation(token.0, TokenElevation, (&raw mut elevation).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut size) != 0
            && elevation.TokenIsElevated != 0
    }
}

pub fn dragging() -> bool {
    // SAFETY: só números.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|button| unsafe { GetAsyncKeyState(button.into()) } < 0)
}

/// Sem isto as posições vinham na escala de cada ecrã.
pub fn true_pixels() {
    // SAFETY: antes de qualquer janela; se falhar, só a escala muda.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
