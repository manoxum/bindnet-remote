//! A forma da seta do Windows, para quem vê a desenhar do seu lado: assim o rato mexe logo, sem
//! esperar que a imagem vá e volte.
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

use super::super::{Media, Output};
use super::capture::Capture;
use super::whose::Whose;

/// De quanto em quanto se olha, e se repete mesmo sem mudar (quem chega a meio precisa de a saber).
const LOOK: Duration = Duration::from_millis(20);
const AGAIN: Duration = Duration::from_secs(1);

/// As setas do sistema e o nome que o CSS lhes dá.
const KNOWN: [(PCWSTR, &str); 12] = [
    (IDC_IBEAM, "text"),
    (IDC_HAND, "pointer"),
    (IDC_WAIT, "wait"),
    (IDC_APPSTARTING, "progress"),
    (IDC_CROSS, "crosshair"),
    (IDC_SIZEWE, "ew-resize"),
    (IDC_SIZENS, "ns-resize"),
    (IDC_SIZENWSE, "nwse-resize"),
    (IDC_SIZENESW, "nesw-resize"),
    (IDC_SIZEALL, "move"),
    (IDC_NO, "not-allowed"),
    (IDC_HELP, "help"),
];

pub struct Pointer {
    shape: &'static str,
    looked: Instant,
    told: Instant,
    /// Só no ecrã inteiro: numa janela solta, o rato dela não é o do sistema.
    whose: Option<Whose>,
}

impl Pointer {
    pub fn new(output: &Output, what: &str) -> Pointer {
        let whose = (!what.starts_with("window:")).then(Whose::new);
        let pointer = Pointer { shape: shape(), looked: Instant::now(), told: Instant::now(), whose };
        let _ = output.send(Media::Cursor(pointer.shape));
        pointer
    }

    pub fn tell(&mut self, output: &Output, capture: &Capture) {
        if self.looked.elapsed() < LOOK {
            return;
        }
        self.looked = Instant::now();
        if let Some(shown) = self.whose.as_mut().and_then(Whose::changed) {
            capture.show_pointer(shown);
        }
        let now = shape();
        if now != self.shape || self.told.elapsed() >= AGAIN {
            (self.shape, self.told) = (now, Instant::now());
            let _ = output.send(Media::Cursor(now));
        }
    }
}

/// O nome que o CSS dá à seta que está no ecrã; as desenhadas pelos programas ficam na normal.
fn shape() -> &'static str {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: estrutura local com o tamanho dito; os identificadores do sistema não se libertam.
    unsafe {
        if GetCursorInfo(&mut info).is_err() {
            return "default";
        }
        KNOWN.iter().find(|(id, _)| LoadCursorW(None, *id).is_ok_and(|cursor| cursor == info.hCursor)).map_or("default", |(_, name)| name)
    }
}

/// Põe no ponteiro deste computador a forma com este nome; uma que não se conheça fica a normal.
pub fn show(name: &str) {
    let id = KNOWN.iter().find(|(_, known)| *known == name).map_or(IDC_ARROW, |(id, _)| *id);
    // SAFETY: setas do sistema, que não se libertam.
    unsafe { SetCursor(LoadCursorW(None, id).ok()) };
}

/// A forma mudou com o ponteiro parado: se estiver sobre a janela, ela volta a pô-la.
pub fn refresh(window: *mut std::ffi::c_void) {
    let mut at = Default::default();
    // SAFETY: estrutura local; a mensagem só vai para a janela de quem chama.
    unsafe {
        if GetCursorPos(&mut at).is_ok() && WindowFromPoint(at) == HWND(window) {
            let _ = PostMessageW(Some(HWND(window)), WM_SETCURSOR, Default::default(), Default::default());
        }
    }
}
