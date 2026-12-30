//! O estilo que esconde a janela e de quem é o esconderijo: a cada `VIEW` (mudar de tamanho também)
//! começa uma captura nova antes ou depois de a anterior acabar, e só a mais recente a repõe.
use std::sync::{Mutex, MutexGuard};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, w};

const PROP: *const u16 = w!("BindnetVeil");

struct Holder {
    window: isize,
    id: u64,
    /// O brilho antes de esconder: quem toma conta compara com este, não com o da janela escondida.
    light: f32,
}

static HOLDER: Mutex<Option<Holder>> = Mutex::new(None);

fn holder() -> MutexGuard<'static, Option<Holder>> {
    HOLDER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Esconde (ou toma conta do que já está escondido) e devolve o brilho de antes; `None`: não deu.
pub fn take(window: isize, id: u64, light: f32) -> Option<f32> {
    let mut holder = holder();
    if let Some(held) = holder.as_mut().filter(|held| held.window == window && hides(window as HWND)) {
        eprintln!("janela: já estava escondida; a captura nova toma conta");
        held.id = id;
        redraw(window as HWND);
        return Some(held.light);
    }
    hide(window as HWND).then(|| {
        *holder = Some(Holder { window, id, light });
        light
    })
}

/// Repõe a janela, se ainda for de quem pede.
pub fn give(window: isize, id: u64) {
    let mut holder = holder();
    if holder.as_ref().is_some_and(|held| held.window == window && held.id == id) {
        show(window as HWND);
        *holder = None;
    }
}

// Uma janela parada não dava imagem nova por onde se ver se a captura aguenta.
fn redraw(window: HWND) {
    // SAFETY: só pede que se redesenhe.
    unsafe { RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN) };
}

/// Se a janela está escondida: a cortina não se mostra.
pub fn hides(window: HWND) -> bool {
    // SAFETY: só pergunta.
    !unsafe { GetPropW(window, PROP) }.is_null()
}

/// Escondida, não apanha o rato; só enquanto o outro computador lá clica. À vista, nada muda.
pub fn touchable(window: HWND, on: bool) {
    // SAFETY: só perguntas e um estilo. Mudar o estilo espera pelo programa: primeiro vê-se,
    // com prazo, se responde, para um programa parado não prender quem chama.
    unsafe {
        if !hides(window) || SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 100, std::ptr::null_mut()) == 0 {
            return;
        }
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let style = if on { style & !WS_EX_TRANSPARENT } else { style | WS_EX_TRANSPARENT };
        SetWindowLongW(window, GWL_EXSTYLE, style as i32);
    }
}

/// Uma janela que já era translúcida à sua maneira não se mexe: não se saberia repor.
fn hide(window: HWND) -> bool {
    // SAFETY: muda o estilo e a opacidade de uma janela; se não se puder, falha sem mais.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE);
        if style as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT) != 0 {
            eprintln!("janela: já é translúcida à sua maneira (estilo {style:#x}); não se mexe");
            return false;
        }
        if SetPropW(window, PROP, std::ptr::without_provenance_mut(1)) == 0 {
            eprintln!("janela: o Windows não deixou marcar a janela");
            return false;
        }
        SetWindowLongW(window, GWL_EXSTYLE, style | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32);
        if SetLayeredWindowAttributes(window, 0, 1, LWA_ALPHA) == 0 {
            eprintln!("janela: o Windows não deixou mudar a opacidade");
            show(window);
            return false;
        }
    }
    redraw(window);
    true
}

fn show(window: HWND) {
    // SAFETY: desfaz só o que `hide` fez.
    unsafe {
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        SetWindowLongW(window, GWL_EXSTYLE, GetWindowLongW(window, GWL_EXSTYLE) & !((WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32));
        RemovePropW(window, PROP);
    }
    redraw(window);
}

unsafe extern "system" fn left(window: HWND, _: LPARAM) -> BOOL {
    if hides(window) {
        eprintln!("janela: tinha ficado escondida; reposta");
        show(window);
    }
    1
}

/// No arranque: repõe o que um agente que morreu tenha deixado escondido.
pub fn recover() {
    // SAFETY: a função só mexe nas janelas com a nossa marca.
    unsafe { EnumWindows(Some(left), 0) };
}
