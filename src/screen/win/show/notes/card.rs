//! A janela dos avisos, por cima da projeção, que o rato atravessa menos no botão de encerrar.
use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::buttons::{Press, buttons};
use super::paint::{BACK, draw, scale};
use super::wall::Wall;

const OPAQUE: u8 = 245;
/// Dito à janela da projeção: «Abortar pedido».
pub const REFUSE: u32 = WM_APP + 4;

#[derive(Clone, PartialEq)]
pub enum Kind {
    Bar(String),
    Wall(Wall),
    Countdown(u32),
}

// O que `proc` tem para desenhar; há uma janela de avisos por processo.
thread_local! { static SHOWN: RefCell<Option<Kind>> = const { RefCell::new(None) }; }

pub struct Card {
    window: HWND,
    area: (i32, i32, i32, i32),
}

impl Card {
    pub fn new(owner: HWND, area: (i32, i32, i32, i32)) -> Card {
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        // SAFETY: a classe e a janela são deste fio, e a dona leva-a consigo ao fechar.
        unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.style = CS_HREDRAW | CS_VREDRAW;
            class.lpfnWndProc = Some(proc);
            class.lpszClassName = w!("BindnetProjectionNote");
            class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            RegisterClassW(&class);
            let none = std::ptr::null_mut();
            let window = CreateWindowExW(style, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, owner, none, none, std::ptr::null());
            SetLayeredWindowAttributes(window, 0, OPAQUE, LWA_ALPHA);
            Card { window, area }
        }
    }

    pub fn cover(&mut self, area: (i32, i32, i32, i32)) {
        self.area = area;
    }

    /// `None`: nada a dizer, e a imagem volta a ir direta ao ecrã.
    pub fn show(&self, kind: Option<Kind>) {
        if SHOWN.with_borrow(|shown| *shown == kind) {
            return;
        }
        let Some(wanted) = kind.clone() else {
            SHOWN.set(kind);
            // SAFETY: a janela é deste fio.
            unsafe { ShowWindow(self.window, SW_HIDE) };
            return;
        };
        let (left, top, width, height) = self.area;
        let unit = scale(self.window);
        let (wide, tall) = match &wanted {
            Kind::Bar(text) => (unit(760).min(width - unit(32)), unit(if text.chars().count() > 90 { 72 } else { 48 })),
            Kind::Wall(wall) => (unit(820).min(width), unit(if wall.words()[1].chars().count() > 105 { 100 } else { 80 })),
            Kind::Countdown(_) => (unit(560).min(width), unit(330).min(height)),
        };
        let y = match wanted {
            Kind::Bar(_) => top + height - tall - unit(24),
            Kind::Wall(_) => top + unit(24),
            Kind::Countdown(_) => top + (height - tall) / 2,
        };
        let button = !matches!(wanted, Kind::Bar(_));
        SHOWN.set(kind);
        // SAFETY: a janela é deste fio; só ela muda de estilo, sítio e forma.
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT as isize;
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, if button { style & !through } else { style | through });
            SetWindowRgn(self.window, CreateRoundRectRgn(0, 0, wide + 1, tall + 1, unit(22), unit(22)), 0);
            SetWindowPos(self.window, HWND_TOP, left + (width - wide) / 2, y, wide, tall, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            InvalidateRect(self.window, std::ptr::null(), 1);
        }
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    // SAFETY: a janela é a da mensagem e os objetos criados aqui apagam-se antes de sair.
    unsafe {
        let mut room: RECT = std::mem::zeroed();
        GetClientRect(window, &mut room);
        match message {
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(window, &mut paint);
                let brush = CreateSolidBrush(BACK);
                FillRect(dc, &room, brush);
                DeleteObject(brush);
                SetBkMode(dc, TRANSPARENT as i32);
                SHOWN.with_borrow(|shown| draw(window, dc, room, shown.as_ref()));
                EndPaint(window, &paint);
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_LBUTTONUP => {
                let at = POINT { x: i32::from(second as i16), y: i32::from((second >> 16) as i16) };
                let pressed = SHOWN.with_borrow(|shown| {
                    let all = shown.as_ref().map(|kind| buttons(window, room, kind)).unwrap_or_default();
                    all.into_iter().find(|button| button.ready && PtInRect(&button.place, at) != 0).map(|button| button.press)
                });
                if let Some(press) = pressed {
                    let told = if press == Press::End { WM_CLOSE } else { REFUSE };
                    PostMessageW(GetWindow(window, GW_OWNER), told, 0, 0);
                }
                0
            }
            _ => DefWindowProcW(window, message, first, second),
        }
    }
}
