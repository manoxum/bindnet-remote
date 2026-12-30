//! Há um arrasto de ficheiros? O Windows não o diz: vê-se a imagem que o segue, ou um ponteiro que
//! não é nenhum dos de sempre.
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub fn dragging_files() -> bool {
    // SAFETY: só perguntas, para memória nossa.
    unsafe {
        let image = FindWindowW(w!("SysDragImage"), std::ptr::null());
        if !image.is_null() && IsWindowVisible(image) != 0 {
            return true;
        }
        let mut cursor = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..std::mem::zeroed() };
        if GetCursorInfo(&mut cursor) == 0 || cursor.flags != CURSOR_SHOWING || cursor.hCursor.is_null() {
            return false;
        }
        let usual = [IDC_ARROW, IDC_IBEAM, IDC_HAND, IDC_CROSS, IDC_SIZEALL, IDC_SIZEWE, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZENESW, IDC_WAIT, IDC_APPSTARTING];
        usual.into_iter().all(|name| LoadCursorW(std::ptr::null_mut(), name) != cursor.hCursor)
    }
}
