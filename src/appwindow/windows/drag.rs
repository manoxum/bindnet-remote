//! O que se faz no princípio e no fim de cada arrasto, com a razão de cada um que não passa.
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::watch::{INJECTED, MOVING, REMOTE, TARGETS, bit, button_down, tell};
use super::{Moved, inject, lift, window};
use crate::appwindow::detect::{is_move, touching, whereabouts};
use crate::appwindow::log::note;
use crate::input::edge::Area;
use crate::wire::frames::Side;

/// Onde a janela estava quando se pegou nela: se acabar no mesmo sítio, desistiu-se (Escape).
static FROM: Mutex<Option<Area>> = Mutex::new(None);

pub fn cursor() -> (f64, f64) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    (at.x.into(), at.y.into())
}

/// Porque é que este arrasto não conta; `None`, conta.
fn refusal(hwnd: HWND, injected: bool) -> Option<&'static str> {
    // Puxada pelo visor do outro nó: continua solta.
    if injected && inject::shared() == hwnd as isize {
        return Some("arrasto da janela já solta, feito pelo outro nó");
    }
    if !button_down() {
        return Some("arrasto sem botão do rato premido (teclado, ou largado muito depressa)");
    }
    if !window::shareable(hwnd) {
        return Some("a janela arrastada não se pode soltar (sem barra de título, escondida ou minimizada)");
    }
    let Some(area) = window::bounds(hwnd) else { return Some("não se soube onde está a janela arrastada") };
    (!is_move(cursor(), area)).then_some("a janela foi agarrada pela moldura (mudar o tamanho)")
}

/// O título, se a janela é um visor do Bindnet.
fn viewer(hwnd: HWND) -> Option<String> {
    let mut title = [0u16; 128];
    // SAFETY: o sistema escreve no máximo o tamanho dado.
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    Some(String::from_utf16_lossy(&title[..length])).filter(|title| crate::appwindow::protocol::is_viewer(title))
}

pub(super) unsafe extern "system" fn on_move(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW || hwnd.is_null() {
        return;
    }
    let handle = hwnd as isize;
    if event == EVENT_SYSTEM_MOVESIZESTART {
        let injected = REMOTE.load(Ordering::Relaxed) != 0;
        match refusal(hwnd, injected) {
            Some(why) => note(why),
            None => {
                INJECTED.store(injected, Ordering::Relaxed);
                *FROM.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = window::bounds(hwnd);
                lift::fresh();
                // Um visor não atravessa como esqueleto: larga-se na porta e muda-se o espelho.
                if viewer(hwnd).is_some() {
                    lift::silence();
                }
                MOVING.store(handle, Ordering::Relaxed);
                super::portal::window();
                tell(Moved::Started { injected });
            }
        }
    } else if MOVING.swap(0, Ordering::Relaxed) == handle {
        dropped(hwnd);
    }
}

/// Longe das portas o arrasto é só do Windows, a não ser que o monitor mostre um nó: sabe-o o centro.
fn landed(hwnd: HWND, at: (f64, f64), injected: bool) {
    let from = FROM.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    // Botão ainda premido no fim: foi Escape, mesmo que a janela tenha mudado de tamanho.
    if viewer(hwnd).is_none() && !button_down() && (from.is_none() || window::bounds(hwnd) != from) {
        tell(Moved::Landed { window: hwnd as isize, at, injected });
    }
}

fn dropped(hwnd: HWND) {
    let (handle, injected) = (hwnd as isize, INJECTED.load(Ordering::Relaxed));
    // Puxada pela pessoa daqui: volta a ser só daqui.
    if inject::shared() == handle {
        if !injected {
            tell(Moved::Lost(handle));
        }
        return;
    }
    let at = cursor();
    let Some(screen) = window::screen_at(at) else { return note("largada fora de todos os monitores") };
    let reached: Vec<Side> = touching(at, screen).collect();
    if reached.is_empty() {
        note(&format!("janela largada longe das bordas do ecrã ({})", whereabouts(at, screen)));
        return landed(hwnd, at, injected);
    }
    let sides: Vec<Side> = reached
        .iter()
        .copied()
        .filter(|side| TARGETS.load(Ordering::Relaxed) & bit(*side) != 0 && crate::input::edge::door::within(screen, *side, at.0, at.1))
        .collect();
    if sides.is_empty() {
        note(&format!("largada fora da porta, ou numa borda sem nó que possa mostrar a janela (largada em {reached:?}; {})", whereabouts(at, screen)));
        landed(hwnd, at, injected);
    } else if let Some(title) = viewer(hwnd) {
        tell(Moved::Mirror { title, sides, injected });
    } else if window::out_of_reach(hwnd) {
        note("janela de administrador: não passa");
        window::warn_elevated();
    } else {
        tell(Moved::Dropped { window: handle, sides, injected });
    }
}
