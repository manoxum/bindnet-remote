//! O desenho da pega e do painel da faixa lateral (a miniatura é o DWM que a põe).
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use super::{BUTTONS, HEADER, SHOWN, scaled};

unsafe fn text(dc: HDC, words: &str, mut place: RECT) {
    let words: Vec<u16> = words.encode_utf16().collect();
    // SAFETY: o texto tem o tamanho dito.
    unsafe { DrawTextW(dc, words.as_ptr(), words.len() as i32, &mut place, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX) };
}

pub(super) unsafe fn draw(side: HWND) {
    let open = SHOWN.get().2;
    // SAFETY: os objetos criados aqui são apagados antes de sair.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(side, &mut paint);
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(side, &mut area);
        let brush = CreateSolidBrush(0x0028_1b15);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00f8_f4f1);
        if open {
            text(dc, "Janela espelhada   ›", RECT { bottom: scaled(side, HEADER), ..area });
            let row = RECT { top: area.bottom - scaled(side, BUTTONS), ..area };
            text(dc, "Desvincular", RECT { right: area.right / 2, ..row });
            text(dc, "Fechar", RECT { left: area.right / 2, ..row });
        } else {
            text(dc, "‹", area);
        }
        EndPaint(side, &paint);
    }
}
