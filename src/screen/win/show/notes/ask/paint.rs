//! A imagem do pedido e a prova de que é verdadeira, que fica sempre fora dela.
use windows_sys::Win32::Graphics::Gdi::*;

use super::super::layout::Place;
use super::Shot;

pub unsafe fn picture(dc: HDC, shot: &Shot, [left, top, right, bottom]: Place) {
    let (width, height) = shot.size;
    // SAFETY: a descrição diz o tamanho certo dos píxeis, de cima para baixo; o agente já o conferiu.
    unsafe {
        let mut about: BITMAPINFO = std::mem::zeroed();
        about.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        (about.bmiHeader.biWidth, about.bmiHeader.biHeight) = (width, -height);
        (about.bmiHeader.biPlanes, about.bmiHeader.biBitCount) = (1, 32);
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
        let bits = shot.pixels.as_ptr().cast();
        StretchDIBits(dc, left, top, right - left, bottom - top, 0, 0, width, height, bits, &about, DIB_RGB_COLORS, SRCCOPY);
    }
}
