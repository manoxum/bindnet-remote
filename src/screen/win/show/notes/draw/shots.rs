//! As cenas da doca em ficheiros, para se verem sem abrir janelas.
use windows_sys::Win32::Graphics::Gdi::*;

use super::super::{layout::plan, tests::all};
use super::{View, measure};

/// Com `BINDNET_DOCK_SHOTS=<pasta>`, escreve cada cena como se vê no monitor.
#[test]
fn shots_when_asked() {
    let Ok(folder) = std::env::var("BINDNET_DOCK_SHOTS") else { return };
    let (width, dots) = (1280, 96);
    for (name, scene) in all() {
        // SAFETY: desenho em memória; tudo se apaga no fim.
        let (height, pixels) = unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let plan = plan(&scene, (width, 1080), dots, |text, letter| measure(dc, dots, text, letter));
            let mut about: BITMAPINFO = std::mem::zeroed();
            about.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (about.bmiHeader.biWidth, about.bmiHeader.biHeight) = (width, -plan.height);
            (about.bmiHeader.biPlanes, about.bmiHeader.biBitCount) = (1, 32);
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, &about, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let old = SelectObject(dc, map);
            View { scene: &scene, plan: &plan, width, dots, hover: None, seconds: 1.0 }.paint(dc);
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (width * plan.height * 4) as usize).to_vec();
            SelectObject(dc, old);
            DeleteObject(map);
            DeleteDC(dc);
            (plan.height, pixels)
        };
        let mut file = b"BM".to_vec();
        file.extend((54 + pixels.len() as u32).to_le_bytes());
        for part in [0u32, 54, 40, width as u32, -height as u32, 0x0020_0001, 0, pixels.len() as u32, 0, 0, 0, 0] {
            file.extend(part.to_le_bytes());
        }
        file.extend(pixels);
        std::fs::write(format!("{folder}/{name}.bmp"), file).expect("a pasta existe");
    }
}
