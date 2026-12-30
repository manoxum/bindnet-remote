//! Esconder de verdade a janela espelhada: fica onde está, com alfa 1 em 255 (com 0 deixava de
//! receber cliques), e deixa passar o rato a quem está sentado (`touchable`). A captura é vigiada:
//! se escurecer, a janela volta e fica a cortina.
//! A marca vai na própria janela, para um agente que morra a meio a repor no arranque seguinte.
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D};

mod probe;
mod style;

pub use style::{hides, recover, touchable};

const EVERY: Duration = Duration::from_millis(500);
const SILENCE: Duration = Duration::from_secs(2);

static VEILS: AtomicU64 = AtomicU64::new(1);

pub struct Veil {
    /// `None`: não é uma janela, ou não se deixou esconder (fica a cortina).
    window: Option<isize>,
    id: u64,
    /// O brilho antes de esconder; `None` enquanto está à vista.
    before: Option<f32>,
    checked: Instant,
    /// Chegou uma imagem boa já com a janela escondida.
    seen: bool,
    /// Imagens chegadas logo depois de esconder, cedo demais para contarem (para o registo).
    early: u32,
}

impl Veil {
    pub fn new(what: &str) -> Veil {
        let window = what.strip_prefix("window:").and_then(|handle| handle.parse().ok());
        Veil { window, id: VEILS.fetch_add(1, Ordering::Relaxed), before: None, checked: Instant::now(), seen: false, early: 0 }
    }

    /// Com cada imagem captada, já depois de a primeira ter saído.
    pub fn look(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, picture: &ID3D11Texture2D) {
        let Some(window) = self.window else { return };
        if self.before.is_some() && self.checked.elapsed() < EVERY {
            self.early += u32::from(!self.seen);
            return;
        }
        self.checked = Instant::now();
        let Ok(light) = probe::light(device, context, picture) else { return };
        match self.before {
            None => {
                self.before = style::take(window, self.id, light);
                if self.before.is_some() {
                    eprintln!("janela: escondida; a imagem continua vigiada");
                } else {
                    eprintln!("janela: não se deixa esconder; fica a cortina");
                    self.window = None;
                }
            }
            Some(before) if before > 8.0 && light < before * 0.2 => {
                eprintln!("janela: a imagem escureceu ao esconder ({before:.0} para {light:.0}); volta a cortina");
                style::give(window, self.id);
                (self.window, self.before) = (None, None);
            }
            Some(_) => self.seen = true,
        }
    }

    /// Sem imagens depois de esconder, não se sabe se a captura aguenta: volta a cortina.
    pub fn silent(&mut self) {
        let Some(window) = self.window else { return };
        if self.before.is_some() && !self.seen && self.checked.elapsed() > SILENCE {
            eprintln!("janela: sem imagens depois de esconder ({} nos primeiros 500 ms, que não contaram); volta a cortina", self.early);
            style::give(window, self.id);
            (self.window, self.before) = (None, None);
        }
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        if let Some(window) = self.window.filter(|_| self.before.is_some()) {
            style::give(window, self.id);
        }
    }
}
