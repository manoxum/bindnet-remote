//! No Windows: o gancho do rato vê o botão premido ao bater na borda, e a faixa é uma janela à
//! frente de tudo que recebe o arrasto (`IDropTarget`), num fio próprio enquanto existir.
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{Given, Zone, drop_target};
use crate::appwindow::system::Moved;
use crate::wire::frames::Side;

/// Lados com quem receba, e o lado da faixa aberta: um bit por lado.
static AIMED: AtomicU8 = AtomicU8::new(0);
static SHOWN: AtomicU8 = AtomicU8::new(0);
static CARRYING: AtomicBool = AtomicBool::new(false);
/// Estilos do controlo de texto: centrado, e que apanha o rato (sem isto o arrasto atravessa-o).
const CENTRED: u32 = 0x1;
const NOTIFY: u32 = 0x100;
/// Passos do relógio (50 ms) sem botão, e fora da faixa, até fechar.
const RELEASED: u32 = 6;
const AWAY: u32 = 24;

pub fn aim(sides: impl IntoIterator<Item = Side>) {
    AIMED.store(sides.into_iter().fold(0, |all, side| all | 1 << side as u8), Ordering::Relaxed);
}

/// Só com um arrasto a atravessar: o resto vê-o o gancho do rato (`holds`).
pub fn ask(side: Side) {
    if CARRYING.load(Ordering::Relaxed) && primary_down() {
        crate::appwindow::windows::tell(Moved::Held(side));
    }
}

pub fn carrying(on: bool) {
    CARRYING.store(on, Ordering::Relaxed);
}

pub fn dismiss() {
    SHOWN.store(0, Ordering::Relaxed);
}

/// Chamado pelo gancho do rato só quando se empurra uma borda: `true`, o rato não sai por ela.
pub fn holds(side: Side) -> bool {
    if CARRYING.load(Ordering::Relaxed) {
        return false;
    }
    let bit = 1 << side as u8;
    let shown = SHOWN.load(Ordering::Relaxed);
    if shown != 0 {
        return shown & bit != 0;
    }
    if AIMED.load(Ordering::Relaxed) & bit == 0 || !button_down() {
        return false;
    }
    SHOWN.store(bit, Ordering::Relaxed);
    crate::appwindow::windows::tell(Moved::Held(side));
    true
}

/// Só o botão principal leva um arrasto; com os botões trocados é o direito do aparelho.
fn primary_down() -> bool {
    // SAFETY: só perguntas.
    unsafe { GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON.into() } else { VK_LBUTTON.into() }) < 0 }
}

pub fn can_carry() -> bool {
    true
}

fn button_down() -> bool {
    // SAFETY: só perguntas.
    [VK_LBUTTON, VK_RBUTTON].into_iter().any(|key| unsafe { GetAsyncKeyState(key.into()) } < 0)
}

pub fn show(zone: Zone) -> impl Future<Output = Given> + Send + 'static {
    let (done, files) = oneshot::channel();
    std::thread::spawn(move || {
        let given = run(&zone);
        SHOWN.store(0, Ordering::Relaxed);
        let _ = done.send(given);
    });
    async move { files.await.unwrap_or(Given::Nothing) }
}

/// A faixa junto à borda do monitor onde está o cursor.
fn place(side: Side) -> RECT {
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut at = POINT { x: 0, y: 0 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: empty, rcWork: empty, dwFlags: 0 };
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        GetCursorPos(&mut at);
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    let mut area = info.rcWork;
    match side {
        Side::Left => area.right = area.left + 160,
        Side::Right => area.left = area.right - 160,
        Side::Top => area.bottom = area.top + 72,
        Side::Bottom => area.top = area.bottom - 72,
    }
    area
}

fn run(zone: &Zone) -> Given {
    let text: Vec<u16> = OsString::from(&zone.text).encode_wide().chain(Some(0)).collect();
    let area = place(zone.side);
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    // SAFETY: a janela é deste fio, que atende as mensagens até a fechar; os textos acabam em zero.
    unsafe {
        let (none, menu) = (std::ptr::null_mut(), std::ptr::null_mut());
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let flags = WS_POPUP | WS_VISIBLE | WS_BORDER | CENTRED | NOTIFY;
        let strip = CreateWindowExW(style, w!("STATIC"), text.as_ptr(), flags, area.left, area.top, width, height, none, menu, none, std::ptr::null());
        if strip.is_null() {
            return Given::Nothing;
        }
        SetTimer(strip, 1, 50, None);
        let target = drop_target::register(strip, zone);
        let (mut released, mut away, mut given) = (0, 0, Given::Nothing);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_TIMER {
                let mut at = POINT { x: 0, y: 0 };
                GetCursorPos(&mut at);
                let inside = at.x >= area.left && at.x < area.right && at.y >= area.top && at.y < area.bottom;
                released = if button_down() { 0 } else { released + 1 };
                away = if inside { 0 } else { away + 1 };
                if released >= RELEASED || away >= AWAY {
                    break;
                }
            }
            DispatchMessageW(&message);
            if let Some(found) = target.as_ref().and_then(drop_target::Registered::take) {
                given = found;
                break;
            }
        }
        drop(target);
        DestroyWindow(strip);
        given
    }
}
