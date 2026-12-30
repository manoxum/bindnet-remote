//! Os gestos do visor, presos à janela solta: o rato só anda dentro dela, um clique só conta se o
//! que está por baixo é dela, e uma tecla só vai se ela estiver em primeiro plano.
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::window;
use crate::appwindow::origin::Gesture;
use crate::input::Act;
use crate::screen::win::veil;

static SHARED: AtomicIsize = AtomicIsize::new(0);
/// Um empréstimo novo anula o fecho que o anterior deixou marcado.
static LOANS: AtomicU32 = AtomicU32::new(0);

pub(super) fn shared() -> isize {
    SHARED.load(Ordering::Relaxed)
}

/// A janela enquanto está solta: fica à frente, para os cliques lhe chegarem.
pub struct Target {
    window: isize,
    was_topmost: bool,
    /// Onde estava o ponteiro de quem usa este computador, enquanto está emprestado.
    cursor: Option<POINT>,
}

impl Target {
    pub fn new(handle: isize) -> Target {
        let hwnd = handle as HWND;
        // SAFETY: pedidos sobre uma janela; se já não existe, falham sem mais.
        let was_topmost = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
        // Largada na borda, ficava em parte fora do ecrã, onde o rato não chega.
        window::pull_inside(hwnd);
        raise(hwnd, HWND_TOPMOST);
        unsafe { SetForegroundWindow(hwnd) };
        SHARED.store(handle, Ordering::Relaxed);
        Target { window: handle, was_topmost, cursor: None }
    }

    /// O que sobra para o sistema fazer, pelo caminho de sempre; o apontar faz-se aqui.
    pub fn take(&mut self, gesture: Gesture) -> Option<Act> {
        let hwnd = self.window as HWND;
        match gesture {
            Gesture::Point(x, y) => {
                let area = window::bounds(hwnd)?;
                let at = |from: f64, size: f64, part: f64| (from + part.clamp(0.0, 1.0) * (size - 1.0)) as i32;
                // SAFETY: só move o cursor.
                unsafe { SetCursorPos(at(area.x, area.width, x), at(area.y, area.height, y)) };
                None
            }
            Gesture::Button(code, down) => {
                if down && !under_cursor(hwnd) {
                    return None;
                }
                Some(Act::Button(code, down))
            }
            Gesture::Scroll(dx, dy) => under_cursor(hwnd).then_some(Act::Scroll(dx, dy)),
            Gesture::Key(code, down) => {
                // As teclas que saem da janela já não chegam aqui (ver origin.rs).
                (!down || belongs(unsafe { GetForegroundWindow() }, hwnd)).then_some(Act::Key(code, down))
            }
            // Nada a fazer aqui: só se diz se o centro o pode aplicar.
            Gesture::Held => belongs(unsafe { GetForegroundWindow() }, hwnd).then_some(Act::Scroll(0, 0)),
        }
    }

    /// Muda o tamanho da moldura que se vê, em píxeis, sem a levar para fora do monitor.
    pub fn resize(&mut self, width: u16, height: u16) {
        window::resize(self.window as HWND, width.into(), height.into());
    }

    pub fn borrow(&mut self) {
        LOANS.fetch_add(1, Ordering::Relaxed);
        // Antes de apontar e de clicar: escondida, o clique passava por ela.
        veil::touchable(self.window as HWND, true);
        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: `at` é nosso.
        if self.cursor.is_none() && unsafe { GetCursorPos(&mut at) } != 0 {
            self.cursor = Some(at);
        }
    }

    /// Um instante depois, para o clique já ter sido injetado no sítio certo.
    pub fn give_back(&mut self) {
        let Some(POINT { x, y }) = self.cursor.take() else { return };
        let (window, loan) = (self.window, LOANS.load(Ordering::Relaxed));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            // SAFETY: só move o cursor.
            unsafe { SetCursorPos(x, y) };
            if LOANS.load(Ordering::Relaxed) == loan {
                veil::touchable(window as HWND, false);
            }
        });
    }

    /// O que estava premido larga-o o centro; aqui não fica nada guardado.
    pub fn release(&mut self) {}
}

impl Drop for Target {
    fn drop(&mut self) {
        SHARED.store(0, Ordering::Relaxed);
        if !self.was_topmost {
            raise(self.window as HWND, HWND_NOTOPMOST);
        }
    }
}

fn raise(hwnd: HWND, place: HWND) {
    // SAFETY: não move nem muda o tamanho. Sem esperar: um programa parado não prende o agente.
    unsafe { SetWindowPos(hwnd, place, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
}

/// A própria janela (ou um filho dela), ou um diálogo ou menu que ela tenha como dono. A janela
/// solta pode ser ela própria um diálogo com dono: sobe-se a cadeia até a encontrar.
fn belongs(other: HWND, shared: HWND) -> bool {
    // SAFETY: só perguntas; uma janela nula responde nula.
    let mut at = if other.is_null() { other } else { unsafe { GetAncestor(other, GA_ROOT) } };
    for _ in 0..16 {
        if at.is_null() || at == shared {
            break;
        }
        at = unsafe { GetWindow(at, GW_OWNER) };
    }
    at == shared && !shared.is_null()
}

fn under_cursor(shared: HWND) -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe {
        GetCursorPos(&mut at);
        belongs(WindowFromPoint(at), shared)
    }
}
