//! O desenho do cartão da faixa e da referência, com as cores das janelas do Bindnet, claro ou
//! escuro como o sistema. O texto é o da janela: título e, depois de uma quebra, a linha de apoio.
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DrawIconEx, GetCursorPos, GetPropW, GetWindowRect, GetWindowTextW, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT,
};
use windows_sys::w;

use super::paint;

/// Fundo, texto, apagado, linha, realce e o seu fundo (como em `panel/static/app.css`).
const LIGHT: [u32; 6] = [0xffffff, 0x151922, 0x626a79, 0xe1e4ea, 0x087e58, 0xe6f4ee];
const DARK: [u32; 6] = [0x151b28, 0xf1f4f8, 0x98a3b5, 0x263041, 0x1fbf86, 0x14332a];

/// Onde a janela guarda o ícone a desenhar à esquerda do texto.
pub const ICON: *const u16 = w!("bindnet-icon");
/// Presente: a janela é o esqueleto de outra.
pub const SKELETON: *const u16 = w!("bindnet-skeleton");
/// Fundo dos blocos do esqueleto.
const SOFT: [u32; 2] = [0xeef0f4, 0x1f2738];

/// Cantos redondos e o desenho próprio numa janela de texto.
pub fn dress(window: HWND) {
    let round = DWMWCP_ROUND;
    // SAFETY: a janela é do fio que chama; o valor tem o tamanho dito.
    unsafe {
        DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), size_of_val(&round) as u32);
        SetWindowSubclass(window, Some(proc), 1, 0);
        InvalidateRect(window, std::ptr::null(), 1);
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, second: LPARAM, id: usize, _: usize) -> LRESULT {
    // SAFETY: a janela é a da mensagem.
    unsafe {
        match message {
            WM_PAINT => draw(window),
            WM_ERASEBKGND => return 1,
            WM_NCDESTROY => {
                RemoveWindowSubclass(window, Some(proc), id);
                return DefSubclassProc(window, message, first, second);
            }
            _ => return DefSubclassProc(window, message, first, second),
        }
        0
    }
}

pub(crate) fn light() -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut size);
    }
    value != 0
}

fn colour(rgb: u32) -> u32 {
    rgb >> 16 | rgb & 0xff00 | (rgb & 0xff) << 16
}

unsafe fn draw(window: HWND) {
    // SAFETY: os objetos criados aqui são apagados antes de sair; os textos têm o tamanho dito.
    unsafe {
        let (mut area, mut screen, mut at): (RECT, RECT, POINT) = (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
        GetWindowRect(window, &mut screen);
        GetCursorPos(&mut at);
        let over = at.x >= screen.left && at.x < screen.right && at.y >= screen.top && at.y < screen.bottom;
        (area.right, area.bottom) = (screen.right - screen.left, screen.bottom - screen.top);
        let [back, ink, muted, line, accent, tint] = if light() { LIGHT } else { DARK };
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        if !GetPropW(window, SKELETON).is_null() {
            let mut label = [0u16; 300];
            let length = GetWindowTextW(window, label.as_mut_ptr(), label.len() as i32).max(0) as usize;
            let soft = SOFT[usize::from(!light())];
            paint::skeleton(dc, window, (area.right, area.bottom), &String::from_utf16_lossy(&label[..length]), [back, ink, muted, line, soft]);
            EndPaint(window, &paint);
            return;
        }
        let brush = CreateSolidBrush(colour(if over { tint } else { back }));
        let pen = CreatePen(PS_SOLID, 1, colour(if over { accent } else { line }));
        let (old_brush, old_pen) = (SelectObject(dc, brush), SelectObject(dc, pen));
        RoundRect(dc, 0, 0, area.right, area.bottom, 16, 16);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut text = [0u16; 300];
        let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
        let mut lines = text[..length].split(|unit| *unit == u16::from(b'\n'));
        let icon = GetPropW(window, ICON);
        if !icon.is_null() {
            paint::block(dc, [12, area.bottom / 2 - 32, 64, 64], 12, tint);
            if !paint::picture(dc, window, [16, area.bottom / 2 - 28], 56, tint) {
                DrawIconEx(dc, 28, area.bottom / 2 - 16, icon, 32, 32, 0, std::ptr::null_mut(), DI_NORMAL);
            }
            let (label, hint) = (lines.next(), lines.next());
            let words = |line: Option<&[u16]>| line.map(String::from_utf16_lossy);
            paint::files(dc, area.right, &words(label).unwrap_or_default(), words(hint).as_deref(), [ink, muted, accent, back]);
        }
        let tall = area.bottom > 70;
        let parts = [(lines.next(), -18, 700, ink), (lines.next(), -15, 400, muted)];
        let mut top = if tall { area.bottom / 2 - 24 } else { 8 };
        for (line, height, weight, tone) in parts.into_iter().filter(|_| icon.is_null()) {
            let Some(line) = line else { continue };
            let font = CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0, CLEARTYPE_QUALITY.into(), 0, w!("Segoe UI"));
            let old = SelectObject(dc, font);
            SetTextColor(dc, colour(tone));
            let mut place = RECT { left: 12, top, right: area.right - 12, bottom: area.bottom };
            let used = DrawTextW(dc, line.as_ptr(), line.len() as i32, &mut place, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
            top += used + 6;
            SelectObject(dc, old);
            DeleteObject(font);
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(brush);
        DeleteObject(pen);
        EndPaint(window, &paint);
    }
}
