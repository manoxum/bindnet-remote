//! A imagem parada escurece: um véu preto entre ela e a doca, só enquanto o aviso durar. Em uso normal não existe
//! no ecrã, e a imagem vai direta ao monitor.
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::dock::Area;
use super::scene::{Ring, Scene};

/// O sinal de que há um pedido ou o bloqueio à frente.
pub const SHIELD: &str = "\u{ea18}";
/// De 255: a imagem fica com 60 % da luz.
const DARK: u8 = 102;

pub struct Veil {
    window: HWND,
}

impl Veil {
    pub fn new(owner: HWND) -> Veil {
        // SAFETY: a classe e a janela são deste fio, e a dona leva-a consigo ao fechar.
        unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(DefWindowProcW);
            class.lpszClassName = w!("BindnetProjectionVeil");
            class.hbrBackground = GetStockObject(BLACK_BRUSH);
            RegisterClassW(&class);
            // O rato passa por ela, para a janela da imagem.
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
            let none = std::ptr::null_mut();
            let window = CreateWindowExW(style, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, owner, none, none, std::ptr::null());
            SetLayeredWindowAttributes(window, 0, DARK, LWA_ALPHA);
            Veil { window }
        }
    }

    /// Cobre o monitor por baixo da doca, ou sai.
    pub fn show(&self, dark: bool, (left, top, width, height): Area, dock: HWND) {
        // SAFETY: as duas janelas são deste fio.
        unsafe {
            if dark {
                SetWindowPos(self.window, dock, left, top, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                ShowWindow(self.window, SW_HIDE);
            }
        }
    }
}

/// Com a ligação caída, ou à espera de que a imagem volte, o que se vê já passou; com um pedido de UAC, ou o bloqueio, o que conta está na doca.
pub fn darkens(scene: &Scene) -> bool {
    scene.still || scene.ask.is_some() || scene.badge == Some(SHIELD) || scene.ring == Some(Ring::Spin)
}

#[cfg(test)]
mod tests {
    use super::super::scene::{back, countdown, deck, exit, late, stopped, told};
    use super::darkens;

    #[test]
    fn only_an_image_that_stopped_darkens() {
        assert!(darkens(&countdown(299)) && darkens(&stopped()));
        assert!(![back("nó"), deck("nó", "", true), exit(), late(), told("Um aviso.")].iter().any(darkens));
    }
}
