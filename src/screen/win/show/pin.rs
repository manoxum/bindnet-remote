//! A janela fica no monitor escolhido, também depois de a disposição dos ecrãs mudar.
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::image::Size;
use crate::wire::messages::Monitor;

const TIMER: usize = 1;
/// Sem mais mudanças durante isto: o sistema retira e volta a pôr os monitores um a um.
const CALM: u32 = 300;

#[derive(Clone)]
pub struct Pin {
    monitor: Monitor,
    room: Size,
}

impl Pin {
    pub fn new(name: &str) -> Option<Pin> {
        find(name).map(|monitor| Pin { room: Size::new((monitor.width, monitor.height)), monitor })
    }

    pub fn area(&self) -> (i32, i32, i32, i32) {
        (self.monitor.x, self.monitor.y, self.monitor.width as i32, self.monitor.height as i32)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.monitor.width, self.monitor.height)
    }

    /// Por onde a imagem sabe que o monitor mudou de tamanho.
    pub fn room(&self) -> Size {
        self.room.clone()
    }

    /// Por cima de tudo só num monitor a mais. No principal estão os avisos e os pedidos deste
    /// computador: tapá-los prendia quem está sentado.
    pub fn style(&self) -> u32 {
        if self.monitor.primary { WS_EX_APPWINDOW } else { WS_EX_APPWINDOW | WS_EX_TOPMOST }
    }

    /// Mostra-a à frente, com o teclado.
    pub fn place(&self, window: HWND) {
        let (x, y, width, height) = self.area();
        let order = if self.monitor.primary { HWND_TOP } else { HWND_TOPMOST };
        // SAFETY: a janela é deste fio.
        unsafe {
            SetWindowPos(window, HWND_TOPMOST, x, y, width, height, SWP_SHOWWINDOW);
            if self.monitor.primary {
                SetWindowPos(window, HWND_NOTOPMOST, x, y, width, height, SWP_SHOWWINDOW);
            }
            SetWindowPos(window, order, x, y, width, height, SWP_SHOWWINDOW | SWP_FRAMECHANGED);
        }
        take_keyboard(window);
    }

    pub fn changed(&self, window: HWND) {
        // SAFETY: a janela é deste fio; o mesmo número recomeça a espera.
        unsafe { SetTimer(window, TIMER, CALM, None) };
    }

    /// Se este aviso do relógio é daqui.
    pub fn owns(id: usize) -> bool {
        id == TIMER
    }

    /// Os ecrãs acalmaram. `true`: é preciso voltar a pôr a janela no lugar.
    pub fn settle(&mut self, window: HWND) -> bool {
        // SAFETY: a janela é deste fio.
        unsafe { KillTimer(window, TIMER) };
        let Some(now) = find(&self.monitor.name) else {
            // Desligado: o sistema leva-a para outro, e lá tapava o que é deste computador.
            // SAFETY: a janela é deste fio.
            unsafe { ShowWindow(window, SW_HIDE) };
            return false;
        };
        eprintln!("visor: os ecrãs mudaram; a projeção volta a {}", now.name);
        self.monitor = now;
        self.room.set(self.size());
        true
    }
}

/// O Windows nega o foco a um programa acabado de abrir, menos a quem partilha a entrada com o da frente: a
/// pessoa pediu a projeção noutra janela, e o que escrever a seguir é para aqui.
fn take_keyboard(window: HWND) {
    // SAFETY: a janela é deste fio, e a partilha desfaz-se logo.
    unsafe {
        let front = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let own = GetCurrentThreadId();
        let shared = front != 0 && front != own && AttachThreadInput(own, front, 1) != 0;
        BringWindowToTop(window);
        SetForegroundWindow(window);
        SetFocus(window);
        if shared {
            AttachThreadInput(own, front, 0);
        }
        if GetForegroundWindow() != window {
            eprintln!("visor: o Windows não deu o teclado à projeção; clique nela para o ter");
        }
    }
}

fn find(name: &str) -> Option<Monitor> {
    crate::input::monitor_list().into_iter().find(|monitor| monitor.name == name)
}
