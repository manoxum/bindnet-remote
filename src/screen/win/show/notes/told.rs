//! O que o agente manda dizer na janela.
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use super::super::input::Input;
use super::super::link::Link;
use super::{HINT, HINT_TIMER, Notes, TEXT_TIMER};
use crate::screen::win::pointer;
use crate::wire::frames::{LOCKED, UAC_REFUSE, VIEW_INFO};
use crate::wire::messages::ViewInfo;

const WANTS_PIN: &str = "O outro computador pede o PIN ou a senha: abra «Ver ecrã».";

impl Notes {
    pub fn told(&mut self, (kind, data): (u8, Vec<u8>), input: &mut Input, link: &Link) {
        if kind == VIEW_INFO {
            if let Ok(info) = serde_json::from_slice(&data) {
                self.info(info, input, link);
            }
        } else if kind == LOCKED {
            self.say(if data.first().is_some_and(|locked| *locked != 0) { WANTS_PIN } else { "" }, 0);
        } else if kind == UAC_REFUSE {
            self.may_refuse(data.first().is_some_and(|may| *may != 0));
        }
        self.card.show(self.now());
    }

    fn info(&mut self, info: ViewInfo, input: &mut Input, link: &Link) {
        if info.close {
            // SAFETY: só põe uma mensagem na fila desta janela.
            unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) };
        } else if let Some(seconds) = info.unseen {
            self.unseen(seconds, link);
        } else if !info.hint.is_empty() {
            self.hint = info.hint;
            self.start(HINT_TIMER, HINT);
        } else if info.countdown > 0 {
            self.countdown = info.countdown;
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
