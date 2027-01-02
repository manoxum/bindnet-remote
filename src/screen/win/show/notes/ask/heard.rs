//! O pedido na janela: o que chega da doca e do teclado, e o que se diz ao agente.
use std::time::Instant;

use bindnet_uac::{Key, view::Reply};
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::hand::keys::{Stroke, Typed};
use super::{ARMS, layout::legible};
use crate::screen::win::show::input::Input;
use crate::screen::win::show::link::Link;
use crate::screen::win::show::notes::dock::{CLICKED, LEFT, PAINTED, PRESSED, TOUCHED};
use crate::screen::win::show::notes::timing::{ARM_TIMER, ASK_TIMER};
use crate::screen::win::show::notes::{Notes, scene::Press};
use crate::wire::frames::UAC_REPLY;
use crate::wire::pane::Pane;

fn key(code: WPARAM) -> Option<Key> {
    [(VK_RETURN, Key::Enter), (VK_ESCAPE, Key::Escape), (VK_TAB, Key::Tab)].into_iter().find(|(one, _)| usize::from(*one) == code).map(|(_, key)| key)
}

/// Nenhuma das teclas que fazem de outra uma combinação.
fn plain() -> bool {
    // SAFETY: lê o estado de uma tecla.
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().all(|key| unsafe { GetKeyState(i32::from(*key)) } >= 0)
}

fn point(at: LPARAM) -> (u16, u16) {
    (at as u16, (at >> 16) as u16)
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
                // Tapado entretanto pela contagem: não se viu.
                if self.countdown == 0 && self.ask.painted(first, now) {
                    if self.ask.restarts() {
                        self.start(ARM_TIMER, ARMS);
                    }
                    say(link, self.ask.shown());
                    self.show();
                }
            }
            TOUCHED => {
                let moving = self.ask.moving();
                self.ask.touch(first, point(second), now);
                if self.ask.moving() != moving {
                    self.show();
                }
            }
            CLICKED => say(link, self.ask.click(first, point(second), now)),
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                return key(first).zip(Stroke::of(message, second)).is_some_and(|(key, stroke)| self.typed(key, stroke, link));
            }
            WM_KILLFOCUS => {
                self.ask.let_go();
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Enter, Esc ou Tab; `true`: não segue para o outro computador.
    fn typed(&mut self, key: Key, stroke: Stroke, link: &Link) -> bool {
        let moving = self.ask.moving();
        let typed = self.ask.typed(key, stroke, plain(), self.countdown == 0, Instant::now());
        if self.ask.moving() != moving {
            self.show();
        }
        match typed {
            Typed::Theirs => return false,
            Typed::Ours(reply) => say(link, reply),
            // SAFETY: só põe uma mensagem na fila desta janela.
            Typed::Leave => drop(unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) }),
        }
        true
    }

    /// O monitor ou a imagem mudaram: pode ter deixado de caber.
    pub(in crate::screen::win::show::notes) fn fit(&mut self) {
        if let Some(size) = self.ask.size() {
            self.ask.fits(legible(size, (self.area.2, self.area.3), self.dock.dots()));
        }
    }

    /// Do agente: o pedido, ou o fim dele.
    pub(in crate::screen::win::show::notes) fn asked(&mut self, pane: Pane) {
        let before = self.ask.busy();
        self.ask.take(pane, Instant::now());
        self.fit();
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
