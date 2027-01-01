//! Uma captura GDI de um retângulo do ecrã, em BGRA, de cima para baixo.
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC,
    ReleaseDC, SRCCOPY, SelectObject,
};

use super::Result;
use super::system::failed;
use super::window::Window;

/// O que se abriu para uma captura, fechado mesmo em erro.
struct Surface {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: só se fecha o que se abriu; apaga-se o contexto antes do bitmap escolhido nele.
        unsafe {
            if !self.memory.is_null() {
                DeleteDC(self.memory);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.screen.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.screen);
            }
        }
    }
}

pub fn grab(window: &Window) -> Result<Vec<u8>> {
    let (width, height) = (window.width, window.height);
    // Um pedido nunca é maior que isto.
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return Err("tamanho de janela fora dos limites".into());
    }
    let mut surface = Surface { screen: std::ptr::null_mut(), memory: std::ptr::null_mut(), bitmap: std::ptr::null_mut() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a estrutura é nossa; o bitmap tem largura x altura x 4 bytes, que é o que se lê.
    unsafe {
        surface.screen = GetDC(std::ptr::null_mut());
        if surface.screen.is_null() {
            return Err(failed("abrir o ecrã"));
        }
        surface.memory = CreateCompatibleDC(surface.screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (width, -height);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount, info.bmiHeader.biCompression) = (1, 32, BI_RGB);
        surface.bitmap = CreateDIBSection(surface.screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if surface.memory.is_null() || surface.bitmap.is_null() || bits.is_null() {
            return Err(failed("preparar a imagem"));
        }
        if SelectObject(surface.memory, surface.bitmap).is_null() {
            return Err(failed("escolher a imagem"));
        }
        if BitBlt(surface.memory, 0, 0, width, height, surface.screen, window.left, window.top, SRCCOPY | CAPTUREBLT) == 0 {
            return Err(failed("BitBlt"));
        }
        GdiFlush();
        Ok(std::slice::from_raw_parts(bits.cast::<u8>(), width as usize * height as usize * 4).to_vec())
    }
}
