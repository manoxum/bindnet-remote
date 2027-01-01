//! Texto e formas do GDI, com as cores e as medidas da doca.
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::w;

use super::super::layout::Place;
use super::orb::Rgb;

/// O GDI quer a cor ao contrário.
fn tone([r, g, b]: Rgb) -> u32 {
    b as u32 * 65536 + g as u32 * 256 + r as u32
}

fn rect([left, top, right, bottom]: Place) -> RECT {
    RECT { left, top, right, bottom }
}

/// Acabado em zero: o Windows lê o endereço mesmo de um texto vazio.
fn ended(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub unsafe fn font(dots: i32, (size, weight): (i32, i32), face: *const u16) -> HFONT {
    // SAFETY: `face` é um texto fixo.
    unsafe { CreateFontW(-size * dots / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0, CLEARTYPE_QUALITY.into(), 0, face) }
}

/// A largura de um texto numa linha só.
pub fn measure(dc: HDC, dots: i32, text: &str, letter: (i32, i32)) -> i32 {
    let wide = ended(text);
    let mut room = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: o contexto é o de quem chama e o tipo de letra apaga-se aqui.
    unsafe {
        let made = font(dots, letter, w!("Segoe UI"));
        let old = SelectObject(dc, made);
        DrawTextW(dc, wide.as_ptr(), -1, &mut room, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(made);
    }
    room.right
}

pub unsafe fn write(dc: HDC, words: &str, place: Place, made: HFONT, colour: Rgb, how: u32) {
    let (wide, mut place) = (ended(words), rect(place));
    // SAFETY: o texto tem o tamanho dito, e o tipo de letra apaga-se aqui.
    unsafe {
        let old = SelectObject(dc, made);
        SetTextColor(dc, tone(colour));
        DrawTextW(dc, wide.as_ptr(), -1, &mut place, how | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(made);
    }
}

pub unsafe fn fill(dc: HDC, place: Place, colour: Rgb, round: i32) {
    // SAFETY: o pincel apaga-se aqui.
    unsafe {
        let brush = CreateSolidBrush(tone(colour));
        let old = (SelectObject(dc, brush), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, place[0], place[1], place[2] + 1, place[3] + 1, round, round);
        SelectObject(dc, old.0);
        SelectObject(dc, old.1);
        DeleteObject(brush);
    }
}
