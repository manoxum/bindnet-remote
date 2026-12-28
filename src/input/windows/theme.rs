//! Enquanto este computador é controlado, a seta do sistema é a do Bindnet; as outras formas
//! (texto, mão, redimensionar) ficam as da pessoa. Nada é gravado.
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input::pointer_art::tint;

#[derive(Default)]
pub struct Theme {
    worn: AtomicBool,
}

impl Theme {
    pub fn wear(&self) {
        if self.worn.load(Ordering::Relaxed) || self.worn.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Some(cursor) = cursor() {
            // O sistema fica dono do cursor e destrói-o.
            unsafe { SetSystemCursor(cursor, OCR_NORMAL) };
        }
    }

    pub fn take_off(&self) {
        if self.worn.swap(false, Ordering::Relaxed) {
            reload();
        }
    }
}

/// Repõe os cursores da pessoa; também no arranque, se o programa caiu com o nosso posto.
pub fn reload() {
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) };
}

/// A seta da pessoa, com a mesma forma, tamanho e ponto que clica, pintada. Lê-se sempre depois
/// de repostos os cursores dela. Uma seta a preto e branco (sem cor) fica como está.
fn cursor() -> Option<HCURSOR> {
    let mut arrow: ICONINFO = unsafe { std::mem::zeroed() };
    if unsafe { GetIconInfo(LoadCursorW(null_mut(), IDC_ARROW), &mut arrow) } == 0 {
        return None;
    }
    let painted = if arrow.hbmColor.is_null() { None } else { paint(&arrow) };
    unsafe {
        DeleteObject(arrow.hbmMask);
        DeleteObject(arrow.hbmColor);
    }
    painted
}

fn paint(arrow: &ICONINFO) -> Option<HCURSOR> {
    let mut size: BITMAP = unsafe { std::mem::zeroed() };
    if unsafe { GetObjectW(arrow.hbmColor, size_of::<BITMAP>() as i32, (&raw mut size).cast()) } == 0 {
        return None;
    }
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size.bmWidth,
        biHeight: -size.bmHeight,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..info.bmiHeader
    };
    let mut pixels = vec![0u32; (size.bmWidth * size.bmHeight) as usize];
    let mut bits = null_mut();
    unsafe {
        let screen = GetDC(null_mut());
        let read = GetDIBits(screen, arrow.hbmColor, 0, size.bmHeight as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), screen);
        if read != size.bmHeight {
            return None;
        }
        let color = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return None;
        }
        for pixel in &mut pixels {
            *pixel = tint(*pixel);
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        let cursor = CreateIconIndirect(&ICONINFO { hbmColor: color, ..*arrow });
        DeleteObject(color);
        (!cursor.is_null()).then_some(cursor)
    }
}
