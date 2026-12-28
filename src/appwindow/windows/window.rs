//! O que se sabe de uma janela: se se pode soltar, onde está e como a apanhar.
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::input::edge::Area;

fn area(rect: RECT) -> Area {
    Area { x: rect.left.into(), y: rect.top.into(), width: (rect.right - rect.left).into(), height: (rect.bottom - rect.top).into() }
}

/// Uma janela normal de um programa: de topo, à vista, com título, e nem a área de trabalho nem a barra.
pub fn shareable(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: só perguntas sobre a janela; o que se escreve é nosso e do tamanho dito.
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        cloaked == 0
            && IsWindowVisible(hwnd) != 0
            && IsIconic(hwnd) == 0
            && GetAncestor(hwnd, GA_ROOT) == hwnd
            && style & WS_CAPTION == WS_CAPTION
            && hwnd != GetShellWindow()
    }
}

/// Um processo com direitos que este não tem (aberto como administrador): o Windows recusa-lhe
/// os gestos, e a janela ficava no outro nó sem se poder usar.
pub fn out_of_reach(hwnd: HWND) -> bool {
    let mut process = 0;
    // SAFETY: só perguntas; os manipuladores abertos fecham-se aqui.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut process);
        let other = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        let elevated = other.is_null() || elevated(other) != Some(false);
        if !other.is_null() {
            CloseHandle(other);
        }
        elevated && self::elevated(GetCurrentProcess()) != Some(true)
    }
}

/// `None`: o sistema não deixou ver, o que acontece com um processo mais privilegiado.
unsafe fn elevated(process: HANDLE) -> Option<bool> {
    let mut token = std::ptr::null_mut();
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut size = 0;
    // SAFETY: o que se escreve é nosso e do tamanho dito.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let read = GetTokenInformation(token, TokenElevation, (&raw mut elevation).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut size);
        CloseHandle(token);
        (read != 0).then_some(elevation.TokenIsElevated != 0)
    }
}

/// O aviso corre num fio próprio: espera pela pessoa.
pub fn warn_elevated() {
    eprintln!("uma janela de administrador não se pode partilhar");
    std::thread::spawn(|| {
        let text = w!("Esta janela foi aberta como administrador e não pode passar para o outro computador.");
        // SAFETY: textos constantes, sem janela dona.
        unsafe { MessageBoxW(std::ptr::null_mut(), text, w!("Bindnet"), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST) };
    });
}

/// A moldura que se vê, sem as margens invisíveis: é o que a captura apanha.
pub fn bounds(hwnd: HWND) -> Option<Area> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `rect` é nosso e do tamanho dito.
    let seen = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut rect).cast(), size_of::<RECT>() as u32) } == 0
        || unsafe { GetWindowRect(hwnd, &mut rect) } != 0;
    seen.then(|| area(rect)).filter(|area| area.width > 0.0 && area.height > 0.0)
}

/// O monitor do ponto.
pub fn screen_at((x, y): (f64, f64)) -> Option<Area> {
    let mut info =
        MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: unsafe { std::mem::zeroed() }, rcWork: unsafe { std::mem::zeroed() }, dwFlags: 0 };
    // SAFETY: `info` é nosso, com o tamanho dito.
    let found = unsafe { GetMonitorInfoW(MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST), &mut info) };
    (found != 0).then(|| area(info.rcMonitor))
}

/// Traz a janela para dentro do monitor onde está o centro dela, sem lhe mudar o tamanho.
pub fn pull_inside(hwnd: HWND) {
    let Some(seen) = bounds(hwnd) else { return };
    let Some(screen) = screen_at((seen.x + seen.width / 2.0, seen.y + seen.height / 2.0)) else { return };
    let inside = |at: f64, size: f64, from: f64, room: f64| at.min(from + room - size).max(from);
    let (dx, dy) = (inside(seen.x, seen.width, screen.x, screen.width) - seen.x, inside(seen.y, seen.height, screen.y, screen.height) - seen.y);
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `rect` é nosso; só se muda a posição.
    unsafe {
        if (dx != 0.0 || dy != 0.0) && GetWindowRect(hwnd, &mut rect) != 0 {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            SetWindowPos(hwnd, std::ptr::null_mut(), rect.left + dx as i32, rect.top + dy as i32, 0, 0, flags);
        }
    }
}

/// `width`, `height`: a moldura visível pretendida (a do sistema é maior), dentro do monitor.
pub fn resize(hwnd: HWND, width: f64, height: f64) {
    let Some(seen) = bounds(hwnd) else { return };
    let Some(screen) = screen_at((seen.x + seen.width / 2.0, seen.y + seen.height / 2.0)) else { return };
    let (width, height) = (width.clamp(200.0, screen.width), height.clamp(150.0, screen.height));
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `rect` é nosso; a janela só muda de tamanho.
    unsafe {
        if IsZoomed(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        }
        if GetWindowRect(hwnd, &mut rect) != 0 {
            let margin = (f64::from(rect.right - rect.left) - seen.width, f64::from(rect.bottom - rect.top) - seen.height);
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, (width + margin.0) as i32, (height + margin.1) as i32, flags);
        }
    }
    pull_inside(hwnd);
}

/// O que é preciso para anunciar e mostrar a janela.
pub struct Picture {
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// Linha do GStreamer que apanha só esta janela (Windows.Graphics.Capture), mesmo tapada.
    pub element: String,
}

/// `handle` vem sempre do arrasto visto aqui, nunca da rede.
pub fn picture(handle: isize) -> Option<Picture> {
    let hwnd = handle as HWND;
    let area = shareable(hwnd).then(|| bounds(hwnd)).flatten()?;
    let mut title = [0u16; 128];
    // SAFETY: o tamanho dado é o do vetor.
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    Some(Picture {
        title: String::from_utf16_lossy(&title[..length]),
        width: area.width as u32,
        height: area.height as u32,
        element: format!("d3d11screencapturesrc capture-api=wgc window-handle={handle} show-cursor=true ! d3d11download"),
    })
}
