//! No Windows: a miniatura que o Explorador mostraria e o ícone da janela, em píxeis.
use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, IBindCtx};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
use windows::core::HSTRING;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DrawIconEx, GCLP_HICON, GetClassLongPtrW, HICON, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
};

use super::{MAX, Preview, Source};

const ICON: i32 = 48;

pub fn of(source: Source) -> Option<Preview> {
    match source {
        Source::File(path) => file(&path),
        Source::Window(window) => icon(window as HWND),
    }
}

fn file(path: &Path) -> Option<Preview> {
    // SAFETY: o COM liga-se e desliga-se neste fio; o bitmap que o sistema dá apaga-se aqui.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let made = (|| {
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>).ok()?;
            let bitmap = factory.GetImage(SIZE { cx: MAX.into(), cy: MAX.into() }, SIIGBF_THUMBNAILONLY).ok()?;
            let found = pixels(bitmap.0);
            DeleteObject(bitmap.0);
            found
        })();
        CoUninitialize();
        made
    }
}

fn icon(window: HWND) -> Option<Preview> {
    let mut handle = 0;
    // SAFETY: perguntas sobre uma janela, com prazo; o ícone é dela e não se destrói.
    unsafe {
        SendMessageTimeoutW(window, WM_GETICON, 1, 0, SMTO_ABORTIFHUNG, 200, &mut handle);
        if handle == 0 {
            handle = GetClassLongPtrW(window, GCLP_HICON);
        }
    }
    if handle == 0 {
        return None;
    }
    // SAFETY: os objetos criados aqui apagam-se antes de sair.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let (memory, bitmap) =
            (CreateCompatibleDC(screen), CreateDIBSection(screen, &top_down(ICON, ICON), DIB_RGB_COLORS, &mut std::ptr::null_mut(), std::ptr::null_mut(), 0));
        let old = SelectObject(memory, bitmap);
        DrawIconEx(memory, 0, 0, handle as HICON, ICON, ICON, 0, std::ptr::null_mut(), DI_NORMAL);
        SelectObject(memory, old);
        let found = pixels(bitmap);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        found
    }
}

fn top_down(width: i32, height: i32) -> BITMAPINFO {
    // SAFETY: uma estrutura de números, toda a zero é válida.
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader =
        BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..info.bmiHeader };
    info
}

/// Os píxeis em RGBA. Um bitmap sem transparência vem com o alfa a zero: fica opaco.
unsafe fn pixels(bitmap: HBITMAP) -> Option<Preview> {
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        let mut shape: BITMAP = std::mem::zeroed();
        GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&raw mut shape).cast());
        let (width, height) = (shape.bmWidth, shape.bmHeight.abs());
        if !(1..=i32::from(MAX)).contains(&width) || !(1..=i32::from(MAX)).contains(&height) {
            return None;
        }
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let screen = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(screen, bitmap, 0, height as u32, rgba.as_mut_ptr().cast(), &mut top_down(width, height), DIB_RGB_COLORS);
        ReleaseDC(std::ptr::null_mut(), screen);
        let opaque = rgba.chunks(4).all(|pixel| pixel[3] == 0);
        for pixel in rgba.chunks_mut(4) {
            pixel.swap(0, 2);
            if opaque {
                pixel[3] = 255;
            }
        }
        (lines == height).then_some(Preview { width: width as u16, height: height as u16, rgba })
    }
}
