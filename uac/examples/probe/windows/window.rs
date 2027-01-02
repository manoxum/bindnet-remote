//! Qual é a janela do pedido: a que está em foco, se for de um `consent.exe` verdadeiro e não
//! cobrir o ecrã todo. Não se sabendo, não há janela.
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible};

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
fn describe(handle: HWND) -> Option<Window> {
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

fn covers_screen(window: &Window) -> bool {
    // SAFETY: a estrutura é nossa e leva o seu tamanho.
    unsafe {
        let mut about: MONITORINFO = std::mem::zeroed();
        about.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(window.handle, MONITOR_DEFAULTTONEAREST), &mut about) == 0 {
            return true;
        }
        let screen = about.rcMonitor;
        window.width >= screen.right - screen.left && window.height >= screen.bottom - screen.top
    }
}

/// A janela a captar, ou porque não há.
pub fn asking(session: u32) -> Result<Window, String> {
    // SAFETY: sem argumentos.
    let handle = unsafe { GetForegroundWindow() };
    let window = describe(handle).ok_or("não há janela em primeiro plano")?;
    // SAFETY: só se pergunta por um identificador.
    let visible = unsafe { IsWindowVisible(handle) } != 0;
    let refused = match () {
        _ if !consent::genuine(window.pid, session) => "não é de um consent.exe verdadeiro",
        _ if !visible || window.width <= 0 || window.height <= 0 => "não está visível",
        _ if covers_screen(&window) => "cobre o ecrã todo",
        _ => return Ok(window),
    };
    Err(format!("{refused}: {}", summary(&window)))
}

pub fn summary(window: &Window) -> String {
    format!("classe «{}», processo {}, {}x{} em ({}, {})", window.class, window.pid, window.width, window.height, window.left, window.top)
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
    // SAFETY: só se pergunta por um identificador.
    let visible = all.into_iter().filter(|one| unsafe { IsWindowVisible(*one) } != 0);
    visible.filter_map(describe).collect()
}
