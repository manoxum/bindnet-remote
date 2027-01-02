//! Qual é a janela do pedido: a que está em foco, se for de um `consent.exe` verdadeiro e não
//! cobrir o ecrã todo. Não se sabendo, não há janela.
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

use bindnet_uac::view::covers;

use super::consent;
use super::system::from_wide;

#[derive(Clone, PartialEq)]
pub struct Window {
    pub handle: HWND,
    pub pid: u32,
    pub class: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Os factos de uma janela, com o retângulo visível (sem as margens invisíveis).
pub fn describe(handle: HWND) -> Option<Window> {
    let mut pid = 0;
    let mut class = [0u16; 128];
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let (mut whole, mut frame) = (empty, empty);
    // SAFETY: tampões nossos com o tamanho declarado; uma janela que saiu só faz falhar.
    unsafe {
        if GetWindowThreadProcessId(handle, &mut pid) == 0 || GetWindowRect(handle, &mut whole) == 0 {
            return None;
        }
        GetClassNameW(handle, class.as_mut_ptr(), class.len() as i32);
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(handle, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut frame).cast(), size) == 0 {
            whole = RECT {
                left: whole.left.max(frame.left),
                top: whole.top.max(frame.top),
                right: whole.right.min(frame.right),
                bottom: whole.bottom.min(frame.bottom),
            };
        }
    }
    let (width, height) = (whole.right - whole.left, whole.bottom - whole.top);
    Some(Window { handle, pid, class: from_wide(&class), left: whole.left, top: whole.top, width, height })
}

/// O tamanho do monitor onde está.
pub fn screen(window: &Window) -> Option<(i32, i32)> {
    // SAFETY: a estrutura é nossa e leva o seu tamanho.
    unsafe {
        let mut about: MONITORINFO = std::mem::zeroed();
        about.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(window.handle, MONITOR_DEFAULTTONEAREST), &mut about) == 0 {
            return None;
        }
        let screen = about.rcMonitor;
        Some((screen.right - screen.left, screen.bottom - screen.top))
    }
}

/// A janela a captar, ou porque não há.
pub fn asking(session: u32) -> Result<Window, String> {
    let window = focused(session)?;
    match screen(&window) {
        Some(screen) if !covers((window.width, window.height), screen) => Ok(window),
        _ => Err(format!("cobre o ecrã: {}", summary(&window))),
    }
}

/// A janela em foco, se for a de um pedido verdadeiro, de qualquer tamanho.
pub fn focused(session: u32) -> Result<Window, String> {
    // SAFETY: sem argumentos.
    let handle = unsafe { GetForegroundWindow() };
    let window = describe(handle).ok_or("não há janela em primeiro plano")?;
    // SAFETY: só se pergunta por um identificador.
    let visible = unsafe { IsWindowVisible(handle) } != 0;
    let refused = match () {
        _ if !consent::genuine(window.pid, session) => "não é de um consent.exe verdadeiro",
        _ if !visible || window.width <= 0 || window.height <= 0 => "não está visível",
        _ => return Ok(window),
    };
    Err(format!("{refused}: {}", summary(&window)))
}

pub fn summary(window: &Window) -> String {
    format!("classe «{}», processo {}, {}x{} em ({}, {})", window.class, window.pid, window.width, window.height, window.left, window.top)
}

/// Com o processo, se o Windows a esconde (`cloaked`), e se deixa passar o rato ou é em camadas.
pub fn full(window: &Window, process: &str) -> String {
    let mut cloaked = 0u32;
    // SAFETY: o tamanho declarado é o de `cloaked`; uma janela que saiu só faz falhar.
    let style = unsafe {
        DwmGetWindowAttribute(window.handle, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        GetWindowLongW(window.handle, GWL_EXSTYLE) as u32
    };
    let marks = [(cloaked != 0, "escondida"), (style & WS_EX_TRANSPARENT != 0, "transparente"), (style & WS_EX_LAYERED != 0, "em camadas")];
    let marks: Vec<_> = marks.into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect();
    format!("{process} {} [{}]", summary(window), marks.join(", "))
}

unsafe extern "system" fn collect(handle: HWND, into: LPARAM) -> i32 {
    // SAFETY: `into` é o vetor de `listed`, vivo durante a enumeração.
    let found = unsafe { &mut *(into as *mut Vec<HWND>) };
    found.push(handle);
    1
}

/// As janelas de topo visíveis destes processos, nesta secretária.
pub fn listed(processes: &[u32]) -> Vec<String> {
    shown().into_iter().filter(|one| processes.contains(&one.pid)).map(|one| summary(&one)).collect()
}

/// Todas as janelas de topo visíveis, nesta secretária, da de cima para a de baixo.
pub fn shown() -> Vec<Window> {
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: o vetor vive durante a chamada.
    unsafe { EnumWindows(Some(collect), (&raw mut all) as LPARAM) };
    // Há janelas do Windows que só se encontram assim. Nem assim é certo que apareçam todas.
    let mut next = std::ptr::null_mut();
    for _ in 0..4096 {
        // SAFETY: só se pergunta por identificadores.
        next = unsafe { FindWindowExW(std::ptr::null_mut(), next, std::ptr::null(), std::ptr::null()) };
        if next.is_null() {
            break;
        }
        if !all.contains(&next) {
            all.push(next);
        }
    }
    // SAFETY: só se pergunta por um identificador.
    let visible = all.into_iter().filter(|one| unsafe { IsWindowVisible(*one) } != 0);
    visible.filter_map(describe).collect()
}
