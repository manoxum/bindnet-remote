//! Põe a janela do monitor extra num de três estados. Só no Windows: é o único sistema que o anuncia.
//! Encontra-a pelo título provisório que a página tomou. Tudo aqui corre num fio à parte, porque um
//! navegador parado prende quem lhe mexe na janela.

/// Entre o agente e a janela: o título provisório a tomar.
pub const WINDOW_STATE: u8 = 130;
pub const STATES: [&str; 3] = ["maximize", "fullscreen", "restore"];

#[cfg(not(windows))]
pub fn place(_title: String, _state: &'static str) {}

/// Só muda o sítio: o tamanho é o que o visor escolher.
#[cfg(not(windows))]
pub fn place_at(_title: String, _x: i32, _y: i32) {}

#[cfg(all(windows, not(test)))]
pub(super) use windows::find_window;
#[cfg(windows)]
pub use windows::{place, place_at};

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_STYLE, GetWindowLongPtrW, GetWindowPlacement, GetWindowTextW, IsWindowVisible, SW_MAXIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS,
        SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT,
        WPF_ASYNCWINDOWPLACEMENT, WS_CAPTION, WS_THICKFRAME,
    };

    /// Como estava cada janela antes do ecrã inteiro.
    static BEFORE: LazyLock<Mutex<HashMap<isize, (isize, WINDOWPLACEMENT)>>> = LazyLock::new(Mutex::default);

    pub fn place(title: String, state: &'static str) {
        std::thread::spawn(move || {
            // A página leva um instante a mudar o título.
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(50));
                if let Some(window) = find_window(&title) {
                    return apply(window, state);
                }
            }
            eprintln!("não se encontrou a janela do monitor extra");
        });
    }

    pub fn place_at(title: String, x: i32, y: i32) {
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(50));
                if let Some(window) = find_window(&title) {
                    let flags = SWP_ASYNCWINDOWPOS | SWP_NOZORDER | SWP_NOSIZE;
                    // SAFETY: não espera pela janela; se já fechou, só dá erro.
                    unsafe { SetWindowPos(window, std::ptr::null_mut(), x, y, 0, 0, flags) };
                    return;
                }
            }
            eprintln!("não se encontrou o visor para o pôr onde o esqueleto foi largado");
        });
    }

    struct Search {
        title: Vec<u16>,
        found: HWND,
    }

    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> i32 {
        // SAFETY: `search` é o `Search` de `find`, vivo enquanto `EnumWindows` corre.
        let search = unsafe { &mut *(search as *mut Search) };
        let mut text = [0u16; 128];
        // SAFETY: o sistema escreve no máximo o tamanho dado.
        let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
        // SAFETY: a janela acabou de ser dada pelo sistema.
        if unsafe { IsWindowVisible(window) } != 0 && text[..length.max(0) as usize].starts_with(&search.title) {
            search.found = window;
            return 0;
        }
        1
    }

    pub fn find_window(title: &str) -> Option<HWND> {
        let mut search = Search { title: title.encode_utf16().collect(), found: std::ptr::null_mut() };
        // SAFETY: `look` só usa `search` durante a chamada.
        unsafe { EnumWindows(Some(look), &raw mut search as LPARAM) };
        (!search.found.is_null()).then_some(search.found)
    }

    fn apply(window: HWND, state: &str) {
        let mut before = BEFORE.lock().unwrap();
        if state == "fullscreen" {
            if before.contains_key(&(window as isize)) {
                return;
            }
            // SAFETY: estruturas nossas, com o tamanho declarado; uma janela que já fechou só dá erro.
            unsafe {
                let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
                placement.length = size_of::<WINDOWPLACEMENT>() as u32;
                let mut screen: MONITORINFO = std::mem::zeroed();
                screen.cbSize = size_of::<MONITORINFO>() as u32;
                let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
                if GetWindowPlacement(window, &mut placement) == 0 || GetMonitorInfoW(monitor, &mut screen) == 0 {
                    return;
                }
                let style = GetWindowLongPtrW(window, GWL_STYLE);
                before.insert(window as isize, (style, placement));
                SetWindowLongPtrW(window, GWL_STYLE, style & !((WS_CAPTION | WS_THICKFRAME) as isize));
                let RECT { left, top, right, bottom } = screen.rcMonitor;
                let flags = SWP_ASYNCWINDOWPOS | SWP_FRAMECHANGED | SWP_NOZORDER;
                SetWindowPos(window, std::ptr::null_mut(), left, top, right - left, bottom - top, flags);
            }
            return;
        }
        if let Some((style, mut placement)) = before.remove(&(window as isize)) {
            placement.flags |= WPF_ASYNCWINDOWPLACEMENT;
            // SAFETY: repõe o que se leu desta janela.
            unsafe {
                SetWindowLongPtrW(window, GWL_STYLE, style);
                SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, SWP_ASYNCWINDOWPOS | SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE);
                SetWindowPlacement(window, &placement);
            }
        }
        // SAFETY: não espera pela janela.
        unsafe { ShowWindowAsync(window, if state == "maximize" { SW_MAXIMIZE } else { SW_RESTORE }) };
    }
}
