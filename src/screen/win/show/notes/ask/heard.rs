//! O pedido na janela: o que chega da doca e do teclado, e o que se diz ao agente.
use std::time::Instant;

use bindnet_uac::{Key, view::Reply};
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::ARMS;
use crate::screen::win::show::input::Input;
use crate::screen::win::show::link::Link;
use crate::screen::win::show::notes::dock::{CLICKED, LEFT, PAINTED, PRESSED};
use crate::screen::win::show::notes::timing::{ARM_TIMER, ASK_TIMER};
use crate::screen::win::show::notes::{Notes, scene::Press};
use crate::wire::frames::UAC_REPLY;
use crate::wire::pane::Pane;

fn key(code: WPARAM) -> Option<Key> {
    [(VK_RETURN, Key::Enter), (VK_ESCAPE, Key::Escape), (VK_TAB, Key::Tab)].into_iter().find(|(one, _)| usize::from(*one) == code).map(|(_, key)| key)
}

fn say(link: &Link, reply: Option<Reply>) {
    if let Some(reply) = reply {
        link.send(UAC_REPLY, &reply.write());
    }
}

impl Notes {
    /// `true`: a mensagem era da doca ou do pedido, e não segue para o outro computador.
    pub fn hear(&mut self, message: u32, first: WPARAM, second: LPARAM, input: &mut Input, link: &Link) -> bool {
        let now = Instant::now();
        match message {
            PRESSED => match Press::of(first) {
                Some(Press::Answer) => {
                    // O que estivesse premido na projeção larga-se: não pode passar por uma resposta.
                    input.release();
                    let reply = self.ask.arm();
                    if reply.is_some() {
                        self.start(ARM_TIMER, ARMS);
                    }
                    say(link, reply);
                    self.show();
                }
                Some(Press::There) if self.ask.open() => {
                    say(link, Some(Reply::Leave));
                    self.asked(Pane::Gone);
                    self.show();
                }
                Some(Press::There | Press::Understood) => {
                    self.ask.understood();
                    self.show();
                }
                _ => self.pressed(first, link),
            },
            LEFT => self.left(),
            PAINTED => {
                let reply = self.ask.painted(first, now);
                if reply.is_some() {
                    if self.ask.arming() {
                        self.start(ARM_TIMER, ARMS);
                    }
                    say(link, reply);
                    self.show();
                }
            }
            CLICKED => say(link, self.ask.click(first, (second as u16, (second >> 16) as u16), now)),
            WM_KEYDOWN | WM_KEYUP if self.ask.holds_keys() => {
                let Some(key) = key(first) else { return false };
                if message == WM_KEYUP {
                    say(link, self.ask.key_up(key, now));
                } else if self.ask.key_down(key, second >> 30 & 1 == 1, now) {
                    // A Esc mantida continua a ser a saída, mesmo com um pedido à frente.
                    // SAFETY: só põe uma mensagem na fila desta janela.
                    unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) };
                }
            }
            _ => return false,
        }
        true
    }

    /// Do agente: o pedido, ou o fim dele.
    pub(in crate::screen::win::show::notes) fn asked(&mut self, pane: Pane) {
        let before = self.ask.busy();
        self.ask.take(pane, Instant::now());
        match (before, self.ask.busy()) {
            (false, true) => self.start(ASK_TIMER, 1000),
            (true, false) => [ASK_TIMER, ARM_TIMER].into_iter().for_each(|timer| self.stop(timer)),
            _ => {}
        }
    }

    /// O anel esvazia-se de segundo a segundo.
    pub(in crate::screen::win::show::notes) fn ask_timer(&mut self, timer: usize) {
        if timer == ARM_TIMER {
            self.ask.armed();
        } else {
            self.ask.expire(Instant::now());
            if self.ask.busy() {
                self.start(ASK_TIMER, 1000);
            }
        }
    }
}
