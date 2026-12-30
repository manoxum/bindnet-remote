//! O desenho da referência no Windows: a miniatura no cartão e o esqueleto de uma janela (barra
//! com ícone, título e botões; por baixo a sugestão do conteúdo), igual ao do GNOME.
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::w;

use crate::preview::Preview;

/// A miniatura de uma janela nossa.
static PICTURE: Mutex<Option<(usize, Preview)>> = Mutex::new(None);

pub fn keep(window: HWND, picture: Option<Preview>) {
    *PICTURE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = picture.map(|picture| (window as usize, picture));
}

fn colour(rgb: u32) -> u32 {
    rgb >> 16 | rgb & 0xff00 | (rgb & 0xff) << 16
}

/// Um bloco de cantos redondos.
pub unsafe fn block(dc: HDC, [left, top, width, height]: [i32; 4], round: i32, fill: u32) {
    // SAFETY: o pincel criado aqui apaga-se antes de sair.
    unsafe {
        let brush = CreateSolidBrush(colour(fill));
        let (old_brush, old_pen) = (SelectObject(dc, brush), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, left, top, left + width + 1, top + height + 1, round, round);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(brush);
    }
}

pub unsafe fn text(dc: HDC, words: &str, mut place: RECT, size: i32, weight: i32, tone: u32) {
    let wide: Vec<u16> = words.encode_utf16().collect();
    // SAFETY: o tipo de letra apaga-se aqui; o texto tem o tamanho dito.
    unsafe {
        let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0, CLEARTYPE_QUALITY.into(), 0, w!("Segoe UI"));
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colour(tone));
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut place, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

/// A miniatura desta janela, dentro de um quadrado de lado `side`, sobre a cor `back`.
pub unsafe fn picture(dc: HDC, window: HWND, [left, top]: [i32; 2], side: i32, back: u32) -> bool {
    let shown = PICTURE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some((_, picture)) = shown.as_ref().filter(|(of, _)| *of == window as usize) else { return false };
    let (width, height) = (i32::from(picture.width), i32::from(picture.height));
    let [red, green, blue] = [back >> 16 & 0xff, back >> 8 & 0xff, back & 0xff];
    // O GDI não mistura transparências: compõe-se já sobre o fundo (em BGR).
    let mixed: Vec<u8> = picture
        .rgba
        .chunks(4)
        .flat_map(|pixel| {
            let mix = |over: u8, under: u32| ((u32::from(over) * u32::from(pixel[3]) + under * (255 - u32::from(pixel[3]))) / 255) as u8;
            [mix(pixel[2], blue), mix(pixel[1], green), mix(pixel[0], red), 255]
        })
        .collect();
    let longest = width.max(height);
    let (wide, high) = (width * side / longest, height * side / longest);
    // SAFETY: os píxeis têm o tamanho que o cabeçalho diz.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader =
            BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..info.bmiHeader };
        SetStretchBltMode(dc, HALFTONE);
        let (x, y) = (left + (side - wide) / 2, top + (side - high) / 2);
        StretchDIBits(dc, x, y, wide, high, 0, 0, width, height, mixed.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
    }
    true
}

/// `colours`: fundo, texto, apagado, linha e bloco.
pub unsafe fn skeleton(dc: HDC, window: HWND, (width, height): (i32, i32), label: &str, [back, ink, muted, line, soft]: [u32; 5]) {
    let (name, from) = label.rsplit_once(" · ").unwrap_or((label, ""));
    // SAFETY: só desenho, no contexto de quem chama.
    unsafe {
        block(dc, [0, 0, width, height], 16, back);
        block(dc, [0, 42, width, 1], 0, line);
        if !picture(dc, window, [14, 11], 20, back) {
            block(dc, [14, 11, 20, 20], 6, soft);
        }
        let dots = width - 14 - 56;
        for dot in 0..3 {
            block(dc, [dots + dot * 22, 15, 12, 12], 12, soft);
        }
        let room = dots - 10;
        let from_width = if from.is_empty() || width <= 320 { 0 } else { 140 };
        text(dc, name, RECT { left: 44, top: 0, right: room - from_width, bottom: 42 }, 14, 700, ink);
        if from_width > 0 {
            text(dc, &format!("de {from}"), RECT { left: room - from_width, top: 0, right: room, bottom: 42 }, 12, 400, muted);
        }
        let inside = height - 42 - 32;
        let side = if width >= 420 { (width * 22 / 100).min(220) } else { 0 };
        for row in 0..if side > 0 { (inside / 26).min(7) } else { 0 } {
            block(dc, [16, 58 + row * 26, side * [90, 70, 80, 55][row as usize % 4] / 100, 14], 8, soft);
        }
        let left = 16 + if side > 0 { side + 16 } else { 0 };
        let wide = width - left - 16;
        let hero = inside * 42 / 100;
        if hero >= 24 {
            block(dc, [left, 58, wide, hero], 10, soft);
        }
        for row in 0..((inside - hero - 12) / 24).clamp(0, 8) {
            block(dc, [left, 58 + hero + 12 + row * 24, wide * [62, 94, 78, 45][row as usize % 4] / 100, 12], 8, soft);
        }
    }
}

/// O cartão dos ficheiros, à direita da miniatura: nome, quantos mais, de quem e onde vai cair.
/// `label`: «nome (+2) · computador»; `colours`: texto, apagado, realce e fundo.
pub unsafe fn files(dc: HDC, width: i32, label: &str, hint: Option<&str>, [ink, muted, accent, back]: [u32; 4]) {
    let (first, from) = label.rsplit_once(" · ").unwrap_or((label, ""));
    let (name, more) = first.rsplit_once(" (+").map_or((first, ""), |(name, more)| (name, more.trim_end_matches(')')));
    let (left, right) = (90, width - 14);
    // SAFETY: só desenho, no contexto de quem chama.
    unsafe {
        let badge = if more.is_empty() { 0 } else { 42 };
        text(dc, name.trim_end_matches('/'), RECT { left, top: 16, right: right - badge, bottom: 38 }, 15, 700, ink);
        if badge > 0 {
            block(dc, [right - 36, 18, 36, 18], 18, accent);
            text(dc, &format!("+{more}"), RECT { left: right - 29, top: 18, right, bottom: 36 }, 12, 700, back);
        }
        if !from.is_empty() {
            text(dc, &format!("de {from}"), RECT { left, top: 39, right, bottom: 57 }, 12, 400, muted);
        }
        if let Some(hint) = hint {
            text(dc, hint, RECT { left, top: 58, right, bottom: 76 }, 12, 700, accent);
        }
    }
}
