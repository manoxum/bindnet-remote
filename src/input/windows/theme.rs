//! Enquanto este computador é controlado, a seta do sistema é a do Bindnet; as outras formas
//! (texto, mão, redimensionar) ficam as da pessoa. Nada é gravado.
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input::pointer_art::arrow;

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

fn cursor() -> Option<HCURSOR> {
    let size = unsafe { GetSystemMetrics(SM_CXCURSOR) }.max(32);
    let (pixels, hot) = arrow(size as u32);
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size,
        biHeight: -size,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..info.bmiHeader
    };
    let mut bits = null_mut();
    unsafe {
        let color = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        // A transparência vem do canal alfa; a máscara só tem de existir.
        let mask = CreateBitmap(size, size, 1, 1, null());
        let icon = ICONINFO { fIcon: 0, xHotspot: hot, yHotspot: hot, hbmMask: mask, hbmColor: color };
        let cursor = CreateIconIndirect(&icon);
        DeleteObject(mask);
        DeleteObject(color);
        (!cursor.is_null()).then_some(cursor)
    }
}
