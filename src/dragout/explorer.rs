//! Para o ensaio: uma janela do Explorador numa pasta nova, num sítio conhecido do ecrã principal.
use std::path::Path;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// O que se procura e o que se achou ao percorrer as janelas.
struct Search {
    name: String,
    /// As que já lá estavam: fechar uma dessas levaria os separadores da pessoa.
    before: Vec<HWND>,
    listing: bool,
    found: HWND,
}

unsafe extern "system" fn look(window: HWND, search: LPARAM) -> i32 {
    // SAFETY: `search` é o nosso `Search`, vivo durante o EnumWindows; os vetores têm o tamanho dito.
    unsafe {
        let search = &mut *(search as *mut Search);
        let (mut class, mut title) = ([0u16; 64], [0u16; 512]);
        let class_length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        let title_length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let folders = String::from_utf16_lossy(&class[..class_length]) == "CabinetWClass";
        if search.listing {
            if folders {
                search.before.push(window);
            }
        } else if folders
            && !search.before.contains(&window)
            && IsWindowVisible(window) != 0
            && String::from_utf16_lossy(&title[..title_length]).contains(&search.name)
        {
            search.found = window;
            return 0;
        }
        1
    }
}

/// Só serve uma janela que não existia antes e que tem no título o nome, único, da pasta.
pub fn open(folder: &Path) -> Option<HWND> {
    let name = folder.file_name()?.to_string_lossy().into_owned();
    let mut search = Search { name, before: vec![], listing: true, found: std::ptr::null_mut() };
    // SAFETY: `search` vive durante a chamada.
    unsafe { EnumWindows(Some(look), (&raw mut search) as LPARAM) };
    search.listing = false;
    std::process::Command::new("explorer.exe").arg(folder).spawn().ok()?;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(100));
        // SAFETY: `search` vive durante a chamada.
        unsafe { EnumWindows(Some(look), (&raw mut search) as LPARAM) };
        if !search.found.is_null() {
            return Some(search.found);
        }
    }
    None
}

/// A área útil do ecrã principal.
pub fn work_area() -> RECT {
    let mut area = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
    // SAFETY: `area` é nosso, do tamanho que o pedido escreve.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) };
    area
}

/// Metade direita, à frente de tudo. Devolve um ponto na lista de ficheiros, se lá estiver mesmo.
pub fn place(window: HWND) -> Option<(i32, i32)> {
    let area = work_area();
    let (width, height) = ((area.right - area.left) / 2, (area.bottom - area.top) * 3 / 4);
    let (left, top) = (area.right - width - 20, area.top + 20);
    // SAFETY: só muda o lugar de uma janela que abrimos.
    unsafe {
        ShowWindow(window, SW_RESTORE);
        SetWindowPos(window, HWND_TOPMOST, left, top, width, height, SWP_SHOWWINDOW);
    }
    std::thread::sleep(Duration::from_millis(1500));
    // À direita do painel de navegação e abaixo das barras.
    let at = POINT { x: left + width * 2 / 3, y: top + height * 2 / 3 };
    // SAFETY: só perguntas.
    (unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) } == window).then_some((at.x, at.y))
}

pub fn close(window: HWND) {
    // SAFETY: só pede à janela que abrimos para fechar.
    unsafe {
        SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        PostMessageW(window, WM_CLOSE, 0, 0);
    }
}
