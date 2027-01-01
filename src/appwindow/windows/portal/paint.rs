//! A janela de uma porta: transparente píxel a píxel, à frente de tudo e sem apanhar o rato.
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::appwindow::doors::art::{self, centre};
use crate::input::edge::Area;
use crate::wire::frames::Side;

/// Texto, apagado: claro e escuro.
const LIGHT: [u32; 2] = [0x151922, 0x626a79];
const DARK: [u32; 2] = [0xf1f4f8, 0x98a3b5];

/// O meio dessa borda, se não houver outro monitor deste computador para lá dela. SAFETY: só uma pergunta ao sistema.
pub(super) fn outer(screen: Area, side: Side) -> Option<(i32, i32)> {
    let (x, y) = middle(screen, side);
    let beyond = POINT { x: x - i32::from(side == Side::Left), y: y - i32::from(side == Side::Top) };
    unsafe { MonitorFromPoint(beyond, MONITOR_DEFAULTTONULL) }.is_null().then_some((x, y))
}

pub(super) fn middle(screen: Area, side: Side) -> (i32, i32) {
    let (x, y) = match side {
        Side::Left => (screen.x, screen.y + screen.height / 2.0),
        Side::Right => (screen.x + screen.width, screen.y + screen.height / 2.0),
        Side::Top => (screen.x + screen.width / 2.0, screen.y),
        Side::Bottom => (screen.x + screen.width / 2.0, screen.y + screen.height),
    };
    (x as i32, y as i32)
}

pub struct Window {
    handle: HWND,
    side: Side,
    at: POINT,
    verb: Vec<u16>,
    name: Vec<u16>,
    light: bool,
    /// É o regresso do que se levou: outra cor, anéis tracejados e a seta para dentro.
    back: bool,
}

impl Window {
    /// `middle`: o meio da borda do monitor, onde fica o centro do círculo.
    pub fn new(side: Side, middle: (i32, i32), verb: &str, name: &str) -> Option<Window> {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (none, menu) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: janela deste fio; os textos acabam em zero.
        let handle = unsafe { CreateWindowExW(style, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, none, menu, none, std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let (cx, cy) = centre(side);
        let wide = |text: &str| text.encode_utf16().collect();
        let at = POINT { x: middle.0 - cx, y: middle.1 - cy };
        // SAFETY: a janela acabada de criar.
        unsafe { ShowWindow(handle, SW_SHOWNOACTIVATE) };
        Some(Window {
            handle,
            side,
            at,
            verb: wide(verb),
            name: wide(name),
            light: crate::dropzone::light(),
            back: verb == "A voltar de" || verb == "Voltar para",
        })
    }

    /// A voltar, a porta cresce da borda; a chegar, encolhe de fora.
    pub fn returns(&self) -> bool {
        self.back
    }

    pub fn show(&mut self, hot: bool, scale: f64, opacity: u8) {
        let canvas = art::draw(self.side, hot, self.light, scale, self.back);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: canvas.width,
            biHeight: -canvas.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            // SAFETY: os campos que faltam são zero.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: a memória do mapa tem `width * height` píxeis de 4 bytes, e só se escreve dentro
        // deles; os objetos criados aqui são apagados antes de sair.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let info = BITMAPINFO { bmiHeader: header, bmiColors: std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !bitmap.is_null() && !bits.is_null() {
                let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), canvas.pixels.len());
                for (to, [r, g, b, _]) in pixels.iter_mut().zip(&canvas.pixels) {
                    *to = [*b, *g, *r, 0];
                }
                let old = SelectObject(dc, bitmap);
                self.words(dc, scale);
                GdiFlush();
                // O GDI estraga a transparência onde escreve: volta a pôr-se, já multiplicada.
                for (to, [.., alpha]) in pixels.iter_mut().zip(&canvas.pixels) {
                    let times = |colour: u8| (u16::from(colour) * u16::from(*alpha) / 255) as u8;
                    *to = [times(to[0]), times(to[1]), times(to[2]), *alpha];
                }
                let size = SIZE { cx: canvas.width, cy: canvas.height };
                let from = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: opacity, AlphaFormat: AC_SRC_ALPHA as u8 };
                UpdateLayeredWindow(self.handle, std::ptr::null_mut(), &self.at, &size, dc, &from, 0, &blend, ULW_ALPHA);
                SelectObject(dc, old);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
    }

    /// O verbo e o nome do destino, dentro do meio círculo.
    unsafe fn words(&self, dc: HDC, scale: f64) {
        let (cx, cy) = centre(self.side);
        let reach = (62.0 * scale) as i32;
        let (middle, top) = match self.side {
            Side::Left => (cx + reach, cy - 12),
            Side::Right => (cx - reach, cy - 12),
            Side::Top => (cx, cy + reach - 16),
            Side::Bottom => (cx, cy - reach - 24),
        };
        let half = if self.side.vertical() { 54 } else { 100 };
        let [ink, muted] = if self.light { LIGHT } else { DARK };
        // SAFETY: os textos têm o tamanho dito; a letra é apagada depois de usada.
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            for (text, size, weight, tone, down) in [(&self.verb, -12, 400, muted, 0), (&self.name, -15, 700, ink, 18)] {
                let font = CreateFontW(size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0, ANTIALIASED_QUALITY.into(), 0, w!("Segoe UI"));
                let old = SelectObject(dc, font);
                SetTextColor(dc, tone >> 16 | tone & 0xff00 | (tone & 0xff) << 16);
                let mut place = RECT { left: middle - half, top: top + down, right: middle + half, bottom: top + down + 22 };
                DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut place, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                SelectObject(dc, old);
                DeleteObject(font);
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: a janela é deste fio.
        unsafe { DestroyWindow(self.handle) };
    }
}
