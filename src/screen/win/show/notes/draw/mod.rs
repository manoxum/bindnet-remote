//! O desenho da doca, no tamanho do monitor: serve a janela e os ensaios, que o veem sem ela.
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::w;

use super::ask;
use super::layout::{CLOCK, LINE, NAME, PUSH, Place, Plan, SMALL, TEXT, TITLE};
use super::scene::{Button, Look, Scene, Size, clock};
pub use letters::measure;
use letters::{fill, font, write};
use orb::{BADGE, CARD, DIM, INK, Mood, PRIMARY, Rgb, WARN, rgb};

mod letters;
mod logo;
pub mod orb;
#[cfg(test)]
mod shots;

const MUTED: Rgb = rgb(0x1d2534);
const EDGE: Rgb = rgb(0x2a3448);
const SHELL: Rgb = rgb(0x07090f);
const DANGER: Rgb = rgb(0xf07076);

/// O que se desenha de uma vez.
pub struct View<'a> {
    pub scene: &'a Scene,
    pub plan: &'a Plan,
    pub width: i32,
    pub dots: i32,
    /// O botão debaixo do rato.
    pub hover: Option<usize>,
    pub seconds: f64,
}

impl View<'_> {
    fn unit(&self, size: i32) -> i32 {
        size * self.dots / 96
    }

    pub unsafe fn paint(&self, dc: HDC) {
        let (scene, plan) = (self.scene, self.plan);
        let (title, note) = match scene.size {
            Size::Deck => (NAME, SMALL),
            Size::Note => (LINE, SMALL),
            Size::Sheet => (TITLE, TEXT),
        };
        let one = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        // SAFETY: tudo no contexto de quem chama.
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            fill(dc, [0, 0, self.width, plan.height], CARD, 0);
            fill(dc, [0, 0, self.width, self.unit(1).max(1)], EDGE, 0);
            if scene.size == Size::Deck {
                let (middle, half) = (self.width / 2, self.unit(40));
                fill(dc, [middle - half, self.unit(3), middle + half, self.unit(7)], PRIMARY, self.unit(4));
            }
            self.orb(dc);
            let face = w!("Segoe UI");
            if let Some(left) = scene.clock {
                write(dc, &clock(left), plan.clock, font(self.dots, CLOCK, face), WARN, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            }
            write(dc, &scene.title, plan.title, font(self.dots, title, face), INK, one);
            let how = if scene.size == Size::Sheet { DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS } else { one };
            write(dc, &scene.note, plan.note, font(self.dots, note, face), DIM, how);
            if let Some(sheet) = &scene.ask {
                ask::paint::picture(dc, &sheet.shot, plan.picture);
                write(dc, &sheet.proof(), plan.proof, font(self.dots, NAME, face), PRIMARY, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            }
            for (at, (button, place)) in scene.buttons.iter().zip(&plan.buttons).enumerate() {
                self.button(dc, button, *place, self.hover == Some(at) && button.ready);
            }
        }
    }

    unsafe fn button(&self, dc: HDC, button: &Button, place: Place, hot: bool) {
        let middle = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        let (face, signs) = (w!("Segoe UI"), w!("Segoe MDL2 Assets"));
        // SAFETY: tudo no contexto de quem chama.
        unsafe {
            if let Look::Tool(sign, on) = button.look {
                if hot {
                    fill(dc, place, MUTED, self.unit(10));
                }
                let ink = if on {
                    PRIMARY
                } else if hot {
                    INK
                } else {
                    DIM
                };
                let [left, top, right, bottom] = place;
                let split = bottom - self.unit(22);
                write(dc, sign, [left, top + self.unit(5), right, split], font(self.dots, (17, 400), signs), ink, middle);
                return write(dc, button.label, [left, split, right, bottom - self.unit(4)], font(self.dots, (12, 400), face), ink, middle);
            }
            let (back, ink) = match button.look {
                _ if !button.ready => (MUTED, DIM),
                Look::Main => (PRIMARY, SHELL),
                Look::Danger => (DANGER, SHELL),
                _ => (if hot { EDGE } else { MUTED }, INK),
            };
            fill(dc, place, back, self.unit(10));
            write(dc, button.label, place, font(self.dots, PUSH, face), ink, middle);
        }
    }

    pub unsafe fn orb(&self, dc: HDC) {
        let (scene, [x, y, side]) = (self.scene, self.plan.orb);
        let mood = Mood { ring: scene.ring, tone: scene.tone, still: scene.still, badge: scene.badge.is_some(), seconds: self.seconds };
        let pixels = orb::draw(side, &mood);
        // SAFETY: a descrição diz o tamanho certo dos píxeis, de cima para baixo.
        unsafe {
            let mut about: BITMAPINFO = std::mem::zeroed();
            about.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (about.bmiHeader.biWidth, about.bmiHeader.biHeight) = (side, -side);
            (about.bmiHeader.biPlanes, about.bmiHeader.biBitCount) = (1, 32);
            SetDIBitsToDevice(dc, x, y, side as u32, side as u32, 0, 0, 0, side as u32, pixels.as_ptr().cast(), &about, DIB_RGB_COLORS);
            if let Some(sign) = scene.badge {
                let at = |part: f64| (f64::from(side) * part) as i32;
                let (from, to) = (at(BADGE.0 - BADGE.1), at(BADGE.0 + BADGE.1));
                let made = font(96, (at(BADGE.1 * 1.15), 400), w!("Segoe MDL2 Assets"));
                write(dc, sign, [x + from, y + from, x + to, y + to], made, SHELL, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
    }
}
