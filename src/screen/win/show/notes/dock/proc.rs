//! O que o Windows pede à janela da doca: desenhar-se, e dizer onde se carregou.
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::super::draw::View;
use super::motion::Shown;
use super::{PRESSED, SHOWN, beat};

/// Desenha-se à parte e copia-se de uma vez, para não piscar.
unsafe fn paint(window: HWND) {
    // SAFETY: os objetos criados aqui apagam-se antes de sair.
    unsafe {
        let mut about: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut about);
        SHOWN.with_borrow(|shown| {
            let Some((area, shown)) = shown else { return };
            let Shown { scene, plan, dots, hover, since, .. } = shown;
            // Parado, as ondas ficam sempre no mesmo sítio.
            let seconds = if shown.moves() { since.elapsed().as_secs_f64() } else { 1.0 };
            let back = CreateCompatibleDC(dc);
            let RECT { left, top, right, bottom } = about.rcPaint;
            let map = CreateCompatibleBitmap(dc, right - left, bottom - top);
            let old = SelectObject(back, map);
            // Só o pedaço que mudou: quase sempre o orbe.
            SetViewportOrgEx(back, -left, -top, std::ptr::null_mut());
            View { scene, plan, width: area.2, dots: *dots, hover: *hover, seconds }.paint(back);
            BitBlt(dc, left, top, right - left, bottom - top, back, left, top, SRCCOPY);
            SelectObject(back, old);
            DeleteObject(map);
            DeleteDC(back);
        });
        EndPaint(window, &about);
    }
}

pub unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        // SAFETY: a janela é a da mensagem.
        WM_PAINT => unsafe { paint(window) },
        WM_TIMER => beat(window),
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_LBUTTONUP => {
            let (x, y) = (i32::from(second as i16), i32::from((second >> 16) as i16));
            let pressed = SHOWN.with_borrow(|shown| {
                let (_, shown) = shown.as_ref()?;
                let at = shown.plan.button((x, y))?;
                shown.scene.buttons.get(at).filter(|button| button.ready).map(|button| button.press)
            });
            if let Some(press) = pressed {
                // SAFETY: só põe uma mensagem na fila da dona.
                unsafe { PostMessageW(GetWindow(window, GW_OWNER), PRESSED, press as usize, 0) };
            }
        }
        // SAFETY: o resto é do sistema.
        _ => return unsafe { DefWindowProcW(window, message, first, second) },
    }
    0
}
