//! O que a conversa, noutro fio, manda dizer na janela.
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub enum News {
    /// Já se pode escrever o código.
    Code,
    Done,
    Failed(String),
}

pub const NEWS: u32 = WM_APP + 1;

#[derive(Clone, Default)]
pub struct Teller(Arc<Mutex<(usize, Vec<News>)>>);

impl Teller {
    /// Antes de a janela existir, fica à espera dela.
    pub fn tell(&self, news: News) {
        let mut shared = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        shared.1.push(news);
        if shared.0 != 0 {
            // SAFETY: só põe uma mensagem na fila da janela.
            unsafe { PostMessageW(shared.0 as HWND, NEWS, 0, 0) };
        }
    }

    pub(super) fn open(&self, window: HWND) {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0 = window as usize;
    }

    pub(super) fn take(&self) -> Vec<News> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).1)
    }
}
