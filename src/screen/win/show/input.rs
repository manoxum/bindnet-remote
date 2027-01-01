//! Rato e teclado da janela, ditos ao agente como a página os diz.
use std::collections::BTreeSet;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_F4, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::image::place::place;
use super::link::Link;
use crate::input::keys;
use crate::screen::win::pointer;
use crate::wire::frames::{BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, KEY, LEAVE, POINTER, SCROLL};

const LEFT: u16 = 272;
const RIGHT: u16 = 273;
const MIDDLE: u16 = 274;
const BACK: u16 = 275;
const FORWARD: u16 = 276;

pub struct Input {
    link: Link,
    held: BTreeSet<(u8, u16)>,
    /// O tamanho da imagem, para saber onde ela está no monitor.
    pub image: (u32, u32),
    /// A forma da seta do outro lado, pelo nome que o CSS lhe dá.
    pub cursor: String,
}

impl Input {
    pub fn new(link: Link) -> Input {
        Input { link, held: BTreeSet::new(), image: (0, 0), cursor: String::new() }
    }

    /// `Some`: a mensagem foi tratada aqui.
    pub fn take(&mut self, window: HWND, message: u32, first: WPARAM, second: LPARAM) -> Option<LRESULT> {
        match message {
            WM_MOUSEMOVE => self.point(window, second),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.button(window, LEFT, true, second),
            WM_LBUTTONUP => self.button(window, LEFT, false, second),
            WM_RBUTTONDOWN => self.button(window, RIGHT, true, second),
            WM_RBUTTONUP => self.button(window, RIGHT, false, second),
            WM_MBUTTONDOWN => self.button(window, MIDDLE, true, second),
            WM_MBUTTONUP => self.button(window, MIDDLE, false, second),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let side = if first >> 16 & 0xffff == 1 { BACK } else { FORWARD };
                self.button(window, side, message == WM_XBUTTONDOWN, second);
                return Some(1);
            }
            WM_MOUSEWHEEL => self.scroll(0, -wheel(first)),
            WM_MOUSEHWHEEL => self.scroll(wheel(first), 0),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // SAFETY: lê o estado de uma tecla.
                if first == usize::from(VK_F4) && unsafe { GetKeyState(VK_MENU.into()) } < 0 {
                    // Uma das saídas: fecha a janela daqui.
                    self.release();
                    // SAFETY: só põe uma mensagem na fila desta janela.
                    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
                } else if !(first == usize::from(VK_CONTROL) && false_control()) {
                    self.key(second, true);
                }
            }
            WM_KEYUP | WM_SYSKEYUP => self.key(second, false),
            // Os carateres não interessam: vão as teclas.
            WM_SETFOCUS => self.link.send(CLIPBOARD, &[]),
            WM_KILLFOCUS => {
                self.release();
                self.link.send(CLIPBOARD_REQUEST, &[]);
            }
            WM_SETCURSOR => {
                pointer::show(&self.cursor);
                return Some(1);
            }
            _ => return None,
        }
        Some(0)
    }

    fn point(&self, window: HWND, at: LPARAM) {
        let (x, y) = (i32::from(at as i16), i32::from((at >> 16) as i16));
        let mut room: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: escreve só na estrutura local.
        unsafe { GetClientRect(window, &mut room) };
        if let Some([x, y]) = place((x, y), self.image, (room.right as u32, room.bottom as u32)) {
            self.link.send(POINTER, &[x.to_be_bytes(), y.to_be_bytes()].concat());
        }
    }

    fn button(&mut self, window: HWND, code: u16, down: bool, at: LPARAM) {
        self.point(window, at);
        self.press(BUTTON, code, down);
        // Com um botão premido, o arrasto continua a chegar fora da imagem.
        // SAFETY: a janela é deste fio.
        unsafe {
            if self.held.iter().any(|(kind, _)| *kind == BUTTON) {
                SetCapture(window);
            } else {
                ReleaseCapture();
            }
        }
    }

    fn key(&mut self, about: LPARAM, down: bool) {
        if let Some(code) = keys::from_scan((about >> 16 & 0xff) as u16, about >> 24 & 1 == 1) {
            self.press(KEY, code, down);
        }
    }

    /// Sem repetições, e só se larga o que foi premido aqui.
    fn press(&mut self, kind: u8, code: u16, down: bool) {
        let changed = if down { self.held.insert((kind, code)) } else { self.held.remove(&(kind, code)) };
        if changed {
            let [high, low] = code.to_be_bytes();
            self.link.send(kind, &[high, low, down.into()]);
        }
    }

    pub fn release(&mut self) {
        if !self.held.is_empty() {
            self.held.clear();
            self.link.send(LEAVE, &[]);
        }
    }

    fn scroll(&self, x: i32, y: i32) {
        self.link.send(SCROLL, &[x.to_be_bytes(), y.to_be_bytes()].concat());
    }
}

fn wheel(first: WPARAM) -> i32 {
    i32::from((first >> 16) as i16)
}

/// O AltGr chega como Ctrl e Alt no mesmo instante: esse Ctrl ninguém o premiu.
fn false_control() -> bool {
    // SAFETY: espreita a fila deste fio sem tirar nada.
    unsafe {
        let mut next: MSG = std::mem::zeroed();
        PeekMessageW(&mut next, std::ptr::null_mut(), WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE) != 0
            && matches!(next.message, WM_KEYDOWN | WM_SYSKEYDOWN)
            && next.wParam == usize::from(VK_MENU)
            && next.lParam >> 24 & 1 == 1
            && next.time == GetMessageTime() as u32
    }
}
