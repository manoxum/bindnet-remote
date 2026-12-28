//! O princípio e o fim de cada arrasto de janela (SetWinEventHook), num fio próprio: nada disto
//! passa pelos ganchos do rato e do teclado.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Moved, inject, window};
use crate::appwindow::detect::{is_move, touching};
use crate::wire::frames::Side;

static EVENTS: OnceLock<UnboundedSender<Moved>> = OnceLock::new();
/// A janela que está a ser movida; zero, nenhuma.
static MOVING: AtomicIsize = AtomicIsize::new(0);
/// Os botões que um nó remoto tem premidos aqui, um bit por botão.
static REMOTE: AtomicU8 = AtomicU8::new(0);
/// Lados com um nó que mostra janelas, um bit por lado.
static TARGETS: AtomicU8 = AtomicU8::new(0);

/// Só a primeira chamada liga o gancho; as seguintes não recebem nada.
pub fn start() -> UnboundedReceiver<Moved> {
    let (events, waiting) = unbounded_channel();
    if EVENTS.set(events).is_ok() {
        std::thread::spawn(hook);
    }
    waiting
}

pub(super) fn tell(moved: Moved) {
    if let Some(events) = EVENTS.get() {
        let _ = events.send(moved);
    }
}

fn bit(side: Side) -> u8 {
    match side {
        Side::Left => 1,
        Side::Right => 2,
        Side::Top => 4,
        Side::Bottom => 8,
    }
}

/// Sem nenhum lado (o que há até o centro o dizer) a borda porta-se como sempre.
pub fn targets(sides: impl IntoIterator<Item = Side>) {
    TARGETS.store(sides.into_iter().fold(0, |all, side| all | bit(side)), Ordering::Relaxed);
}

/// A arrastar uma janela, a borda deste lado não leva o rato: a janela é que vai, ao largar.
/// Chamado pelo gancho do rato: sem arrasto custa uma leitura.
pub fn keeps(side: Side) -> bool {
    let moving = MOVING.load(Ordering::Relaxed);
    if moving == 0 || TARGETS.load(Ordering::Relaxed) & bit(side) == 0 {
        return false;
    }
    // O fim do arrasto pode nunca chegar (programa que rebenta): sem janela ou botão, já acabou.
    // SAFETY: só perguntas.
    let dragging = button_down() && unsafe { IsWindow(moving as HWND) } != 0;
    if !dragging {
        MOVING.store(0, Ordering::Relaxed);
    }
    dragging
}

/// Um botão injetado pelo agente, a pedido de outro nó: um arrasto assim não solta janelas.
pub fn remote_button(code: u16, down: bool) {
    let bit = 1 << (code.wrapping_sub(272) % 8);
    if down {
        REMOTE.fetch_or(bit, Ordering::Relaxed)
    } else {
        REMOTE.fetch_and(!bit, Ordering::Relaxed)
    };
}

/// Há um botão do rato premido (qualquer um dos dois: podem estar trocados).
fn button_down() -> bool {
    // SAFETY: só perguntas.
    [VK_LBUTTON, VK_RBUTTON].into_iter().any(|key| unsafe { GetAsyncKeyState(key.into()) } < 0)
}

fn hook() {
    // SAFETY: `on_move` tem a assinatura pedida e o fio atende mensagens enquanto o gancho durar.
    unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook = SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, std::ptr::null_mut(), Some(on_move), 0, 0, flags);
        if hook.is_null() {
            eprintln!("o Windows não deixou ver o arrasto de janelas");
            return;
        }
        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
    }
}

fn cursor() -> (f64, f64) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    (at.x.into(), at.y.into())
}

unsafe extern "system" fn on_move(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW || hwnd.is_null() {
        return;
    }
    let handle = hwnd as isize;
    if event == EVENT_SYSTEM_MOVESIZESTART {
        // Só arrastos da pessoa daqui: os de um nó remoto não soltam nem puxam janelas.
        let local = REMOTE.load(Ordering::Relaxed) == 0 && button_down();
        if local && window::shareable(hwnd) && window::bounds(hwnd).is_some_and(|area| is_move(cursor(), area)) {
            MOVING.store(handle, Ordering::Relaxed);
        }
    } else if MOVING.swap(0, Ordering::Relaxed) == handle {
        // Puxada pela pessoa daqui: volta a ser só daqui.
        if inject::shared() == handle {
            tell(Moved::Lost(handle));
            return;
        }
        let at = cursor();
        let Some(screen) = window::screen_at(at) else { return };
        let sides: Vec<Side> = touching(at, screen).filter(|side| TARGETS.load(Ordering::Relaxed) & bit(*side) != 0).collect();
        if !sides.is_empty() && window::out_of_reach(hwnd) {
            window::warn_elevated();
        } else if !sides.is_empty() {
            tell(Moved::Dropped { window: handle, sides });
        }
    }
}
