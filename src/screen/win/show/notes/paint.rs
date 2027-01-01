//! O desenho dos avisos da projeção, no tamanho do monitor.
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::w;

use super::buttons::buttons;
use super::card::Kind;

/// Cores em BGR, como o GDI as quer.
pub const BACK: u32 = 0x231d1b;
pub const WHITE: u32 = 0xffffff;
const SOFT: u32 = 0xcec6c3;
const WARM: u32 = 0x54b4ff;
pub const DARK: u32 = 0x1b1614;

/// Medidas pensadas a 96 pontos, no tamanho deste monitor.
pub fn scale(window: HWND) -> impl Fn(i32) -> i32 {
    // SAFETY: só lê.
    let dots = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    move |size| size * dots / 96
}

const LINE: u32 = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
const LINES: u32 = DT_CENTER | DT_WORDBREAK;

unsafe fn text(dc: HDC, words: &str, place: RECT, font: (i32, i32), tone: u32, how: u32) {
    // SAFETY: o contexto é o de quem chama.
    unsafe { write(dc, words, place, (w!("Segoe UI"), font.0, font.1), tone, how) }
}

unsafe fn glyph(dc: HDC, sign: &str, place: RECT, size: i32, tone: u32) {
    // SAFETY: o contexto é o de quem chama.
    unsafe { write(dc, sign, place, (w!("Segoe MDL2 Assets"), size, 400), tone, LINE) }
}

unsafe fn write(dc: HDC, words: &str, mut place: RECT, (face, size, weight): (*const u16, i32, i32), tone: u32, how: u32) {
    let wide: Vec<u16> = words.encode_utf16().collect();
    // SAFETY: o tipo de letra apaga-se aqui; o texto tem o tamanho dito.
    unsafe {
        let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0, CLEARTYPE_QUALITY.into(), 0, face);
        let old = SelectObject(dc, font);
        SetTextColor(dc, tone);
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut place, how | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

pub unsafe fn draw(window: HWND, dc: HDC, room: RECT, shown: Option<&Kind>) {
    let unit = scale(window);
    let row = |top: i32, bottom: i32| RECT { left: unit(28), top: unit(top), right: room.right - unit(28), bottom: unit(bottom) };
    // SAFETY: desenho no contexto de quem chama; o pincel apaga-se aqui.
    unsafe {
        match shown {
            Some(Kind::Bar(words)) => text(dc, words, row(12, 70), (unit(16), 500), WHITE, LINES),
            Some(Kind::Wall(wall)) => {
                let [title, note] = wall.words();
                let right = room.right - unit(if wall.refusable { 322 } else { 178 });
                let words = |top: i32, bottom: i32| RECT { left: unit(74), top: unit(top), right, bottom: unit(bottom) };
                // O escudo do tipo de letra de símbolos do Windows.
                let shield = RECT { left: unit(16), top: 0, right: unit(64), bottom: room.bottom };
                glyph(dc, "\u{ea18}", shield, unit(26), WARM);
                text(dc, &title, words(8, 32), (unit(17), 700), WHITE, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                text(dc, &note, words(33, 94), (unit(14), 400), SOFT, DT_LEFT | DT_WORDBREAK);
            }
            Some(Kind::Countdown(left)) => {
                text(dc, "A ligação caiu", row(30, 66), (unit(26), 800), WHITE, LINE);
                text(dc, &format!("{}:{:02}", left / 60, left % 60), row(74, 170), (unit(76), 800), WARM, LINE);
                text(dc, "A projeção encerra quando a contagem acabar.", row(184, 214), (unit(17), 500), SOFT, LINE);
            }
            None => {}
        }
        for button in shown.map(|kind| buttons(window, room, kind)).unwrap_or_default() {
            let brush = CreateSolidBrush(button.back);
            let (old_brush, old_pen) = (SelectObject(dc, brush), SelectObject(dc, GetStockObject(NULL_PEN)));
            let RECT { left, top, right, bottom } = button.place;
            RoundRect(dc, left, top, right + 1, bottom + 1, unit(12), unit(12));
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            DeleteObject(brush);
            text(dc, button.label, button.place, (unit(14), 700), button.ink, LINE);
        }
    }
}
