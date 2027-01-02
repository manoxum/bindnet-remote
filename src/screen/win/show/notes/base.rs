//! Os comandos da doca: abrem quando o rato fica na base do monitor, e cada botão faz o que diz.
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use super::Notes;
use super::scene::Press;
use super::timing::{BASE_TIMER, HINT, HINT_TIMER, LATE_AFTER, LATE_TIMER};
use crate::screen::win::show::link::Link;
use crate::screen::win::show::sound::MUTED;

/// Quanto o rato tem de ficar na base para os comandos abrirem.
const DWELL: u32 = 1000;
/// Só ao meio da base, em píxeis: à volta costuma estar a barra de tarefas do outro computador.
const MIDDLE: i32 = 180;

/// O ponto é o que abre os comandos, num monitor deste tamanho?
pub(super) fn opens((x, y): (i32, i32), (width, height): (i32, i32)) -> bool {
    y >= height - 1 && (x - width / 2).abs() <= MIDDLE / 2
}

impl Notes {
    /// Carregou-se num botão da doca.
    pub fn pressed(&mut self, code: usize, link: &Link) {
        match Press::of(code) {
            // SAFETY: só põe uma mensagem na fila desta janela.
            Some(Press::End) => unsafe {
                PostMessageW(self.window, WM_CLOSE, 0, 0);
            },
            Some(Press::Link) => self.link(link),
            Some(Press::Refuse) => return self.refuse(link),
            Some(Press::Sound) => drop(MUTED.fetch_not(Ordering::Relaxed)),
            Some(Press::How) => self.explain_exit(),
            Some(Press::Again) => {
                self.late = false;
                self.start(LATE_TIMER, LATE_AFTER);
                link.view(Some("pedido na doca"));
            }
            // Os de um pedido de UAC tratam-se em `ask/heard.rs`.
            Some(Press::Answer | Press::There | Press::Understood) | None => return,
        }
        self.show();
    }

    pub(super) fn explain_exit(&mut self) {
        (self.exit, self.deck) = (true, false);
        self.start(HINT_TIMER, HINT);
    }

    /// O rato ao meio da última linha do monitor abre os comandos, se lá ficar: passar por ela, ou arrastar até ela,
    /// é do outro computador.
    pub fn touch(&mut self, at: LPARAM, dragging: bool) {
        let at = (i32::from(at as i16), i32::from((at >> 16) as i16));
        let touching = !dragging && opens(at, (self.area.2, self.area.3));
        if std::mem::replace(&mut self.touching, touching) != touching {
            if touching { self.start(BASE_TIMER, DWELL) } else { self.stop(BASE_TIMER) }
        }
    }

    /// O rato saiu dos comandos.
    pub fn left(&mut self) {
        (self.deck, self.touching) = (false, false);
        self.show();
    }
}
