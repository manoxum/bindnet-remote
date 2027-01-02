//! O que o agente manda dizer na janela.
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use super::super::input::Input;
use super::super::link::Link;
use super::Notes;
use super::timing::{BACK, BACK_TIMER, BUSY, BUSY_TIMER, LATE_TIMER, TEXT_TIMER};
use crate::screen::win::pointer;
use crate::wire::frames::{CROWD, LOCKED, PATH, UAC_LINK, UAC_REFUSE, UAC_SEEN, VIEW_INFO};
use crate::wire::messages::ViewInfo;
use crate::wire::pane::Pane;

const WANTS_PIN: &str = "O outro computador pede o PIN ou a senha: abra «Ver ecrã».";

impl Notes {
    pub fn told(&mut self, (kind, data): (u8, Vec<u8>), input: &mut Input, link: &Link) {
        let before = self.now();
        if kind == VIEW_INFO {
            if let Ok(info) = serde_json::from_slice(&data) {
                self.info(info, input, link);
            }
        } else if kind == LOCKED {
            self.say(if data.first().is_some_and(|locked| *locked != 0) { WANTS_PIN } else { "" }, 0);
        } else if kind == UAC_REFUSE {
            self.may_refuse(data.first().is_some_and(|may| *may != 0));
        } else if kind == UAC_LINK {
            self.wall.linkable = data.first().is_some_and(|may| *may != 0) && !self.wall.linking();
            self.ask.linkable = self.wall.linkable;
        } else if kind == UAC_SEEN {
            // O que não se percebe não pode deixar o anterior à vista.
            self.asked(Pane::read(&data).unwrap_or(Pane::Gone));
        } else if kind == PATH {
            self.company.path(&data);
        } else if kind == CROWD && self.company.crowd(&data) {
            self.start(BUSY_TIMER, BUSY);
        }
        // Redesenhar sem nada de novo atrasava a imagem: os cursores dos outros também passam por aqui.
        if self.now() != before {
            self.show();
        }
    }

    /// Chegou uma imagem.
    pub fn seen(&mut self) {
        if !self.any {
            self.any = true;
            self.stop(LATE_TIMER);
            eprintln!("visor: primeira imagem no ecrã ao fim de {:.2} s", self.since.elapsed().as_secs_f32());
        }
        if self.late || self.stopped || self.countdown > 0 {
            self.back = self.countdown > 0;
            if self.back {
                self.start(BACK_TIMER, BACK);
            }
            (self.late, self.stopped, self.countdown) = (false, false, 0);
            self.show();
        }
    }

    pub fn stopped(&mut self) {
        self.stopped = true;
        self.show();
    }

    fn info(&mut self, info: ViewInfo, input: &mut Input, link: &Link) {
        if info.close {
            // SAFETY: só põe uma mensagem na fila desta janela.
            unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) };
        } else if let Some(seconds) = info.unseen {
            self.unseen(seconds, link);
        } else if !info.hint.is_empty() {
            self.explain_exit();
        } else if info.countdown > 0 {
            self.countdown = info.countdown;
            self.ask.hidden();
        } else if !info.cursor.is_empty() {
            input.cursor = info.cursor;
            pointer::refresh(self.window);
        } else if !info.error.is_empty() {
            self.say(&info.error, info.gone);
        } else if info.width > 0 && info.height > 0 {
            self.say("", 0);
        }
    }

    fn say(&mut self, text: &str, gone: u8) {
        self.text = text.into();
        self.stop(TEXT_TIMER);
        if gone > 0 {
            self.start(TEXT_TIMER, u32::from(gone) * 1000);
        }
    }
}
