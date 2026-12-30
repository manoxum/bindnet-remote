//! Esconder de verdade a janela espelhada: fica onde está, com alfa 1 em 255 (com 0 deixava de
//! receber cliques), e deixa passar o rato a quem está sentado (`touchable`). A captura é vigiada: se escurecer, a janela volta e fica a cortina.
//! A marca vai na própria janela, para um agente que morra a meio a repor no arranque seguinte.
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, w};

mod probe;

const PROP: *const u16 = w!("BindnetVeil");
const EVERY: Duration = Duration::from_millis(500);
const SILENCE: Duration = Duration::from_secs(2);

pub struct Veil {
    /// `None`: não é uma janela, ou não se deixou esconder (fica a cortina).
    window: Option<isize>,
    /// O brilho antes de esconder; `None` enquanto está à vista.
    before: Option<f32>,
    checked: Instant,
    /// Chegou uma imagem boa já com a janela escondida.
    seen: bool,
}

impl Veil {
    pub fn new(what: &str) -> Veil {
        let window = what.strip_prefix("window:").and_then(|handle| handle.parse().ok());
        Veil { window, before: None, checked: Instant::now(), seen: false }
    }

    /// Com cada imagem captada, já depois de a primeira ter saído.
    pub fn look(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, picture: &ID3D11Texture2D) {
        let Some(window) = self.window else { return };
        if self.before.is_some() && self.checked.elapsed() < EVERY {
            return;
        }
        self.checked = Instant::now();
        let Ok(light) = probe::light(device, context, picture) else { return };
        match self.before {
            None if hide(window as HWND) => {
                eprintln!("janela: escondida; a imagem continua vigiada");
                self.before = Some(light);
            }
            None => {
                eprintln!("janela: não se deixa esconder; fica a cortina");
                self.window = None;
            }
            Some(before) if before > 8.0 && light < before * 0.2 => {
                eprintln!("janela: a imagem escureceu ao esconder ({before:.0} para {light:.0}); volta a cortina");
                show(window as HWND);
                (self.window, self.before) = (None, None);
            }
            Some(_) => self.seen = true,
        }
    }

    /// Sem imagens depois de esconder, não se sabe se a captura aguenta: volta a cortina.
    pub fn silent(&mut self) {
        let Some(window) = self.window else { return };
        if self.before.is_some() && !self.seen && self.checked.elapsed() > SILENCE {
            eprintln!("janela: sem imagens depois de esconder; volta a cortina");
            show(window as HWND);
            (self.window, self.before) = (None, None);
        }
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        if let Some(window) = self.window.filter(|_| self.before.is_some()) {
            show(window as HWND);
        }
    }
}

/// Se a janela está escondida: a cortina não se mostra.
pub fn hides(window: HWND) -> bool {
    // SAFETY: só pergunta.
    !unsafe { GetPropW(window, PROP) }.is_null()
}

/// Escondida, não apanha o rato; só enquanto o outro computador lá clica. À vista, nada muda.
pub fn touchable(window: HWND, on: bool) {
    // SAFETY: só perguntas e um estilo. Mudar o estilo espera pelo programa: primeiro vê-se,
    // com prazo, se responde, para um programa parado não prender quem chama.
    unsafe {
        if !hides(window) || SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 100, std::ptr::null_mut()) == 0 {
            return;
        }
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let style = if on { style & !WS_EX_TRANSPARENT } else { style | WS_EX_TRANSPARENT };
        SetWindowLongW(window, GWL_EXSTYLE, style as i32);
    }
}

/// Uma janela que já era translúcida à sua maneira não se mexe: não se saberia repor.
fn hide(window: HWND) -> bool {
    // SAFETY: muda o estilo e a opacidade de uma janela; se não se puder, falha sem mais.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE);
        if style as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT) != 0 || SetPropW(window, PROP, std::ptr::without_provenance_mut(1)) == 0 {
            return false;
        }
        SetWindowLongW(window, GWL_EXSTYLE, style | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32);
        if SetLayeredWindowAttributes(window, 0, 1, LWA_ALPHA) == 0 {
            show(window);
            return false;
        }
        // Uma janela parada não dava imagem nova por onde se ver se a captura aguenta.
        RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
    true
}

fn show(window: HWND) {
    // SAFETY: desfaz só o que `hide` fez.
    unsafe {
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        SetWindowLongW(window, GWL_EXSTYLE, GetWindowLongW(window, GWL_EXSTYLE) & !((WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32));
        RemovePropW(window, PROP);
        RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

unsafe extern "system" fn left(window: HWND, _: LPARAM) -> BOOL {
    if hides(window) {
        eprintln!("janela: tinha ficado escondida; reposta");
        show(window);
    }
    1
}

/// No arranque: repõe o que um agente que morreu tenha deixado escondido.
pub fn recover() {
    // SAFETY: a função só mexe nas janelas com a nossa marca.
    unsafe { EnumWindows(Some(left), 0) };
}
