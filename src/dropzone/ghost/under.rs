//! O que está por baixo da referência: diz onde vai cair e, parado um instante em cima de uma janela
//! que não está à frente, traz-a para a frente para se poder largar nela.
use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const EVERY: Duration = Duration::from_millis(150);
/// Parado este tempo na mesma janela, ela vem para a frente.
const DWELL: Duration = Duration::from_millis(700);

pub struct Under {
    root: HWND,
    since: Instant,
    looked: Instant,
    raised: bool,
    hint: &'static str,
}

impl Under {
    pub fn new() -> Under {
        let now = Instant::now();
        Under { root: std::ptr::null_mut(), since: now, looked: now - EVERY, raised: false, hint: "" }
    }

    /// `card` é a referência, que o ponteiro atravessa: por baixo está a janela a sério.
    pub fn look(&mut self, card: HWND, label: &str, at: POINT) {
        if self.looked.elapsed() < EVERY {
            return;
        }
        self.looked = Instant::now();
        let mut class = [0u16; 32];
        // SAFETY: só perguntas; o vetor tem o tamanho dito.
        let (root, length) = unsafe {
            let root = GetAncestor(WindowFromPoint(at), GA_ROOT);
            (root, GetClassNameW(root, class.as_mut_ptr(), class.len() as i32).max(0) as usize)
        };
        let class = String::from_utf16_lossy(&class[..length]);
        let hint = match class.as_str() {
            "Progman" | "WorkerW" => "Largar no ambiente de trabalho",
            "CabinetWClass" => "Largar nesta pasta",
            _ => "Largar nas Transferências",
        };
        if hint != self.hint {
            self.hint = hint;
            let text: Vec<u16> = OsString::from(format!("{label}\n{hint}")).encode_wide().chain(Some(0)).collect();
            // SAFETY: a janela é do fio que chama e o texto acaba em zero.
            unsafe {
                SetWindowTextW(card, text.as_ptr());
                InvalidateRect(card, std::ptr::null(), 1);
            }
        }
        if root != self.root {
            (self.root, self.since, self.raised) = (root, Instant::now(), false);
        } else if !self.raised && self.since.elapsed() >= DWELL && !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            self.raised = true;
            // SAFETY: só muda a ordem das janelas; assíncrono, para uma janela parada não prender este fio.
            unsafe {
                if !root.is_null() && root != GetForegroundWindow() && SetForegroundWindow(root) == 0 {
                    SetWindowPos(root, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
            }
        }
    }
}
