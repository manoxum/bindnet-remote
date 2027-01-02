//! Carregar e largar na doca. Num pedido de UAC só conta o que começa e acaba no mesmo sítio, sobre a mesma imagem.
use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::super::ask::layout::inside;
use super::motion::Shown;
use super::{CLICKED, PRESSED, SHOWN, TOUCHED};

/// Mais do que isto, a 96 pontos, é arrastar.
const DRAG: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Button(usize),
    /// A imagem de um pedido: qual, e o ponto dela.
    Picture(usize, (u16, u16)),
}

thread_local! { static DOWN: Cell<Option<(Hit, (i32, i32))>> = const { Cell::new(None) }; }

impl Shown {
    pub fn hit(&self, at: (i32, i32)) -> Option<Hit> {
        if let Some(button) = self.plan.button(at) {
            return self.scene.buttons.get(button).filter(|button| button.ready).map(|button| Hit::Button(button.press as usize));
        }
        let sheet = self.scene.ask.as_ref().filter(|sheet| sheet.armed)?;
        inside(self.plan.picture, sheet.shot.size, at).map(|point| Hit::Picture(sheet.shot.id, point))
    }

    /// O que conta quando se larga aqui o que se carregou ali.
    pub fn released(&self, down: Option<(Hit, (i32, i32))>, at: (i32, i32)) -> Option<Hit> {
        let hit = self.hit(at)?;
        if self.scene.ask.is_none() {
            return Some(hit);
        }
        let (first, from) = down?;
        let near = (at.0 - from.0).abs().max((at.1 - from.1).abs()) <= DRAG * self.dots / 96;
        let same = match (first, hit) {
            (Hit::Picture(one, _), Hit::Picture(other, _)) => one == other && near,
            _ => first == hit,
        };
        same.then_some(hit)
    }
}

fn packed((x, y): (u16, u16)) -> LPARAM {
    (isize::from(y as i16) << 16) | x as isize
}

pub fn mouse(window: HWND, message: u32, second: LPARAM) {
    let at = (i32::from(second as i16), i32::from((second >> 16) as i16));
    if message == WM_LBUTTONDOWN {
        let hit = SHOWN.with_borrow(|shown| shown.as_ref().and_then(|(_, shown)| shown.hit(at)));
        DOWN.set(hit.map(|hit| (hit, at)));
        // Largar fora da doca também chega aqui, para não ficar meio clique à espera.
        // SAFETY: a janela é deste fio.
        unsafe {
            SetCapture(window);
            if let Some(Hit::Picture(id, point)) = hit {
                PostMessageW(GetWindow(window, GW_OWNER), TOUCHED, id, packed(point));
            }
        }
        return;
    }
    let down = DOWN.take();
    let hit = SHOWN.with_borrow(|shown| shown.as_ref().and_then(|(_, shown)| shown.released(down, at)));
    // SAFETY: só põe uma mensagem na fila da dona.
    unsafe {
        ReleaseCapture();
        let owner = GetWindow(window, GW_OWNER);
        match hit {
            Some(Hit::Button(press)) => PostMessageW(owner, PRESSED, press, 0),
            Some(Hit::Picture(id, point)) => PostMessageW(owner, CLICKED, id, packed(point)),
            None => 0,
        };
    }
}
