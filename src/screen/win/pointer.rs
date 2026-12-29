//! A forma da seta do Windows, para quem vê a desenhar do seu lado: assim o rato mexe logo, sem
//! esperar que a imagem vá e volte.
use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::*;

use super::super::{Media, Output};

/// De quanto em quanto se olha, e se repete mesmo sem mudar (quem chega a meio precisa de a saber).
const LOOK: Duration = Duration::from_millis(20);
const AGAIN: Duration = Duration::from_secs(1);

pub struct Pointer {
    shape: &'static str,
    looked: Instant,
    told: Instant,
}

impl Pointer {
    pub fn new(output: &Output) -> Pointer {
        let pointer = Pointer { shape: shape(), looked: Instant::now(), told: Instant::now() };
        let _ = output.send(Media::Cursor(pointer.shape));
        pointer
    }

    pub fn tell(&mut self, output: &Output) {
        if self.looked.elapsed() < LOOK {
            return;
        }
        self.looked = Instant::now();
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
        let known = [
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
        known.iter().find(|(id, _)| LoadCursorW(None, *id).is_ok_and(|cursor| cursor == info.hCursor)).map_or("default", |(_, name)| name)
    }
}
