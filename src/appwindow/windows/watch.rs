//! O princípio e o fim de cada arrasto de janela (SetWinEventHook), num fio próprio: nada disto
//! passa pelos ganchos do rato e do teclado.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows_sys::Win32::UI::Accessibility::SetWinEventHook;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Moved, drag::on_move};
use crate::appwindow::log::note;
use crate::wire::frames::Side;

/// O arrasto em curso é de um botão injetado: não prende a borda do rato daqui.
pub(super) static INJECTED: AtomicBool = AtomicBool::new(false);
static EVENTS: OnceLock<UnboundedSender<Moved>> = OnceLock::new();
/// A janela que está a ser movida; zero, nenhuma.
pub(super) static MOVING: AtomicIsize = AtomicIsize::new(0);
/// Os botões que um nó remoto tem premidos aqui, um bit por botão.
pub(super) static REMOTE: AtomicU8 = AtomicU8::new(0);
/// Lados com um nó que mostra janelas, um bit por lado.
pub(super) static TARGETS: AtomicU8 = AtomicU8::new(0);

/// Só a primeira chamada liga o gancho; as seguintes não recebem nada.
pub fn start() -> UnboundedReceiver<Moved> {
    let (events, waiting) = unbounded_channel();
    if EVENTS.set(events).is_ok() {
        std::thread::spawn(hook);
    }
    waiting
}

pub fn tell(moved: Moved) {
    if let Some(events) = EVENTS.get() {
        let _ = events.send(moved);
    }
}

pub(super) fn bit(side: Side) -> u8 {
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

/// Para o registo: o que está a prender o rato nesta borda.
pub fn why_kept(side: Side, x: f64, y: f64) -> &'static str {
    match () {
        _ if !super::portal::lets(side, x, y) => "borda empurrada a arrastar, fora da porta: o rato fica cá",
        _ if MOVING.load(Ordering::Relaxed) != 0 => "borda empurrada a arrastar uma janela: o rato fica cá",
        _ => "borda empurrada com a faixa de ficheiros aberta: o rato fica cá",
    }
}

/// A arrastar uma janela, a borda deste lado não leva o rato: a janela é que vai, ao largar.
/// Chamado pelo gancho do rato: sem arrasto custa uma leitura.
pub fn keeps(side: Side, x: f64, y: f64) -> bool {
    // Com um arrasto, só a porta passa; o resto da borda é do Windows.
    if !super::portal::lets(side, x, y) {
        return true;
    }
    let moving = MOVING.load(Ordering::Relaxed);
    if moving == 0 {
        // Sem janela a mover-se, um botão premido pode ser um arrasto de ficheiros.
        #[cfg(not(test))]
        return crate::dropzone::holds(side);
        #[cfg(test)]
        return false;
    }
    // Por onde pode atravessar como esqueleto avisa-se o centro, que cancela este arrasto.
    if button_down() {
        super::lift::pushed(moving, side, INJECTED.load(Ordering::Relaxed));
    }
    if INJECTED.load(Ordering::Relaxed) || TARGETS.load(Ordering::Relaxed) & bit(side) == 0 {
        return false;
    }
    // Sem botão já não há arrasto para a borda, mas não se apaga: o aviso do fim chega depois de o
    // botão subir, e sem a janela guardada a largada perdia-se sem registo (ver `pressed`).
    // SAFETY: só perguntas.
    button_down() && unsafe { IsWindow(moving as HWND) } != 0
}

/// O rato de outro nó, com um botão premido, empurra para fora do monitor: o gancho não vê o que é
/// injetado, por isso a faixa de largar ficheiros pede-se daqui.
pub fn shoved(x: i32, y: i32) {
    // SAFETY: só perguntas.
    if REMOTE.load(Ordering::Relaxed) == 0 || !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_null() {
        return;
    }
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    let Some(screen) = super::window::screen_at((at.x.into(), at.y.into())) else { return };
    for side in screen.beyond(x.into(), y.into()) {
        keeps(side, at.x.into(), at.y.into());
    }
}

/// Um botão premido pela pessoa: um arrasto cujo fim nunca chegou (programa que rebenta) já acabou.
pub fn pressed(message: u32) {
    if matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
        MOVING.store(0, Ordering::Relaxed);
    }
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
pub(super) fn button_down() -> bool {
    // SAFETY: só perguntas.
    [VK_LBUTTON, VK_RBUTTON].into_iter().any(|key| unsafe { GetAsyncKeyState(key.into()) } < 0)
}

fn hook() {
    // SAFETY: `on_move` tem a assinatura pedida e o fio atende mensagens enquanto o gancho durar.
    unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook = SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, std::ptr::null_mut(), Some(on_move), 0, 0, flags);
        if hook.is_null() {
            note("o Windows não deixou ver o arrasto de janelas");
            return;
        }
        note("a ver o arrasto de janelas");
        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
    }
}
