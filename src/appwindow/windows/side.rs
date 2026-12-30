//! A faixa lateral da janela espelhada: uma pega na borda direita do ecrã que abre um painel com a
//! miniatura ao vivo (DWM), para a desvincular (volta a ser só daqui) ou a fechar. Vive no fio do
//! contorno e acaba com ele. Os cliques do outro computador não lhe chegam (ver `inject`).
use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{Moved, watch};

mod draw;
use draw::draw;

/// Pega fechada e painel aberto, a 96 pontos por polegada.
const HANDLE: (i32, i32) = (28, 96);
const PANEL: (i32, i32) = (264, 236);
const HEADER: i32 = 32;
const BUTTONS: i32 = 40;

thread_local! {
    /// A janela espelhada, a miniatura registada (0: nenhuma) e se o painel está aberto.
    static SHOWN: Cell<(isize, isize, bool)> = const { Cell::new((0, 0, false)) };
}

pub struct Side(HWND);

impl Side {
    pub fn new(source: HWND) -> Side {
        SHOWN.set((source as isize, 0, false));
        // SAFETY: a classe e a janela são do fio que chama, que atende as mensagens.
        unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(proc);
            class.lpszClassName = w!("BindnetWindowSide");
            class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_HAND);
            RegisterClassW(&class);
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let (none, menu, data) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            let side = CreateWindowExW(style, class.lpszClassName, w!("Bindnet: janelas espelhadas"), WS_POPUP, 0, 0, 0, 0, none, menu, none.cast(), data);
            if !side.is_null() {
                arrange(side);
            }
            Side(side)
        }
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        forget_thumbnail();
        if !self.0.is_null() {
            // SAFETY: a janela é deste fio.
            unsafe { DestroyWindow(self.0) };
        }
    }
}

fn forget_thumbnail() {
    let (source, thumbnail, open) = SHOWN.get();
    if thumbnail != 0 {
        // SAFETY: a miniatura foi registada por este fio.
        unsafe { DwmUnregisterThumbnail(thumbnail) };
        SHOWN.set((source, 0, open));
    }
}

fn scaled(side: HWND, value: i32) -> i32 {
    // SAFETY: só uma pergunta.
    value * unsafe { GetDpiForWindow(side) }.max(96) as i32 / 96
}

/// Encosta à direita do monitor da janela espelhada e, aberto, põe a miniatura.
fn arrange(side: HWND) {
    forget_thumbnail();
    let (source, _, open) = SHOWN.get();
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: empty, rcWork: empty, dwFlags: 0 };
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        GetMonitorInfoW(MonitorFromWindow(source as HWND, MONITOR_DEFAULTTONEAREST), &mut screen);
        let (width, height) = if open { PANEL } else { HANDLE };
        let (width, height) = (scaled(side, width), scaled(side, height));
        let top = (screen.rcWork.top + screen.rcWork.bottom - height) / 2;
        SetWindowPos(side, HWND_TOPMOST, screen.rcWork.right - width, top, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let mut thumbnail = 0;
        if open && DwmRegisterThumbnail(side, source as HWND, &mut thumbnail) == 0 {
            let mut shown: DWM_THUMBNAIL_PROPERTIES = std::mem::zeroed();
            shown.dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE;
            let gap = scaled(side, 8);
            shown.rcDestination = RECT { left: gap, top: scaled(side, HEADER), right: width - gap, bottom: height - scaled(side, BUTTONS) - gap };
            shown.fVisible = 1;
            DwmUpdateThumbnailProperties(thumbnail, &shown);
            SHOWN.set((source, thumbnail, open));
        }
        InvalidateRect(side, std::ptr::null(), 1);
    }
}

fn clicked(side: HWND, x: i32, y: i32) {
    let (source, thumbnail, open) = SHOWN.get();
    let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `area` é nosso.
    unsafe { GetClientRect(side, &mut area) };
    if !open || y < scaled(side, HEADER) {
        SHOWN.set((source, thumbnail, !open));
        arrange(side);
    } else if y >= area.bottom - scaled(side, BUTTONS) {
        if x < area.right / 2 {
            watch::tell(Moved::Lost(source));
        } else {
            // Como o «X»: o que a aplicação tiver por guardar pergunta-o ela. Não se espera por ela.
            // SAFETY: uma janela que já fechou só dá erro.
            unsafe { PostMessageW(source as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

unsafe extern "system" fn proc(side: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    // SAFETY: a janela é a da mensagem.
    unsafe {
        match message {
            WM_PAINT => draw(side),
            WM_LBUTTONUP => clicked(side, (second & 0xffff) as i16 as i32, (second >> 16 & 0xffff) as i16 as i32),
            _ => return DefWindowProcW(side, message, first, second),
        }
    }
    0
}
