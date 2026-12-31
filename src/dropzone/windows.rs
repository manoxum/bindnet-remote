//! No Windows: o gancho do rato vê o botão premido ao bater na borda, e a faixa é uma janela à
//! frente de tudo que recebe o arrasto (`IDropTarget`), num fio próprio enquanto existir.
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Instant;

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::ghost::card;
use super::screen::{button_down, empty_strip, place, primary_down, report, unused};
use super::{Given, QUIET, Zone, drop_target};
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
    if CARRYING.load(Ordering::Relaxed) || unused().is_some_and(|at| at.elapsed() < QUIET) {
        return false;
    }
    let bit = 1 << side as u8;
    if let Some(held) = crate::input::edge::door::strip_holds(SHOWN.load(Ordering::Relaxed), bit, button_down()) {
        return held;
    }
    SHOWN.store(0, Ordering::Relaxed);
    if AIMED.load(Ordering::Relaxed) & bit == 0 || !button_down() {
        return false;
    }
    SHOWN.store(bit, Ordering::Relaxed);
    crate::appwindow::windows::tell(Moved::Held(side));
    true
}

pub fn can_carry() -> bool {
    true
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

fn run(zone: &Zone) -> Given {
    let text: Vec<u16> = OsString::from(&zone.text).encode_wide().chain(Some(0)).collect();
    // A apanhar cobre a borda toda, para estar debaixo do ponteiro, e não se vê; senão é um cartão.
    let area = if zone.take { place(zone.side) } else { super::screen::beside(zone.side) };
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    // SAFETY: a janela é deste fio, que atende as mensagens até a fechar; os textos acabam em zero.
    unsafe {
        let (none, menu) = (std::ptr::null_mut(), std::ptr::null_mut());
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let flags = WS_POPUP | WS_VISIBLE | CENTRED | NOTIFY;
        let strip = CreateWindowExW(style, w!("STATIC"), text.as_ptr(), flags, area.left, area.top, width, height, none, menu, none, std::ptr::null());
        if strip.is_null() {
            return Given::Nothing;
        }
        let mut shade: u8 = if zone.take { 1 } else { 60 };
        SetLayeredWindowAttributes(strip, 0, shade, LWA_ALPHA);
        if !zone.take {
            card::dress(strip);
        }
        SetTimer(strip, 1, 50, None);
        let target = drop_target::register(strip, zone);
        let (mut released, mut away, mut age, mut given, mut cancelled) = (0, 0, 0, Given::Nothing, false);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_TIMER {
                let mut at = POINT { x: 0, y: 0 };
                GetCursorPos(&mut at);
                let inside = at.x >= area.left && at.x < area.right && at.y >= area.top && at.y < area.bottom;
                if !zone.take {
                    // Entra a desvanecer e realça-se com o ponteiro por cima.
                    shade = shade.saturating_add(60);
                    SetLayeredWindowAttributes(strip, 0, shade.min(245), LWA_ALPHA);
                    InvalidateRect(strip, std::ptr::null(), 0);
                }
                released = if button_down() { 0 } else { released + 1 };
                away = if inside { 0 } else { away + 1 };
                if target.as_ref().is_some_and(|target| empty_strip(strip, zone, target.entered(), &mut age)) || released >= RELEASED || away >= AWAY {
                    break;
                }
            }
            DispatchMessageW(&message);
            if let Some(target) = target.as_ref().filter(|_| zone.take) {
                if !cancelled && target.has_paths() {
                    cancelled = true;
                    super::inject::cancel_drag();
                }
                // Só com o arrasto fora daqui, ou seja, já cancelado.
                if let Some(paths) = target.gone().filter(|_| cancelled) {
                    given = Given::Caught(paths);
                    break;
                }
            }
            if let Some(found) = target.as_ref().and_then(drop_target::Registered::take) {
                given = found;
                break;
            }
        }
        if zone.take && !matches!(given, Given::Caught(_)) {
            report(target.as_ref().is_some_and(drop_target::Registered::entered), cancelled, released >= RELEASED, away >= AWAY);
        }
        if target.as_ref().is_some_and(|target| !target.entered()) {
            given = Given::Unused;
            *unused() = Some(Instant::now());
        }
        drop(target);
        DestroyWindow(strip);
        given
    }
}
