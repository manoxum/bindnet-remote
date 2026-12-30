//! O desenho da cortina: tampa escura com moldura vermelha e, ao meio, o título da própria janela
//! («Espelhada em …»).
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const BORDER: i32 = 4;

pub(super) unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != WM_PAINT {
        // SAFETY: o que o sistema passou, devolvido tal e qual.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    // SAFETY: o contexto é desta pintura; os pincéis criados aqui largam-se aqui.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let context = BeginPaint(hwnd, &mut paint);
        let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut area);
        let (red, dark) = (CreateSolidBrush(0x0000_00d0), CreateSolidBrush(0x001e_1e1e));
        FillRect(context, &area, red);
        let mut inside = RECT { left: area.left + BORDER, top: area.top + BORDER, right: area.right - BORDER, bottom: area.bottom - BORDER };
        FillRect(context, &inside, dark);
        DeleteObject(red);
        DeleteObject(dark);
        let mut text = [0u16; 128];
        let length = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
        SetBkMode(context, TRANSPARENT as i32);
        SetTextColor(context, 0x00ff_ffff);
        let old = SelectObject(context, GetStockObject(DEFAULT_GUI_FONT));
        DrawTextW(context, text.as_ptr(), length, &mut inside, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(context, old);
        EndPaint(hwnd, &paint);
    }
    0
}
