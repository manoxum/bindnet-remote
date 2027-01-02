//! De quem é cada tecla: do pedido, ou do outro computador. Puro: recebe o que a mensagem do Windows dizia.
use std::time::Instant;

use bindnet_uac::{Key, view::Reply};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP};

use super::super::Ask;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Down,
    /// Continua premida.
    Held,
    Up,
}

impl Stroke {
    /// Com o Alt em baixo, as mesmas teclas chegam por outras mensagens.
    pub fn of(message: u32, second: LPARAM) -> Option<Self> {
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(if second >> 30 & 1 == 1 { Self::Held } else { Self::Down }),
            WM_KEYUP | WM_SYSKEYUP => Some(Self::Up),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Typed {
    /// É do outro computador.
    Theirs,
    /// É do pedido, com o que houver a responder.
    Ours(Option<Reply>),
    /// A Esc mantida: sai-se da projeção, mesmo com um pedido à frente.
    Leave,
}

impl Ask {
    /// `seen`: o pedido está à vista. As que já vinham premidas continuam a ser do outro computador, até se largarem.
    pub fn typed(&mut self, key: Key, stroke: Stroke, plain: bool, seen: bool, now: Instant) -> Typed {
        match stroke {
            Stroke::Down if seen && self.holds_keys() => {
                self.key_down(key, plain, now);
                Typed::Ours(None)
            }
            Stroke::Down => {
                // Premida outra vez: o largar da anterior perdeu-se, e este já não é daqui.
                self.disown(key);
                Typed::Theirs
            }
            _ if !self.owns(key) => Typed::Theirs,
            Stroke::Up => Typed::Ours(self.key_up(key, plain, now)),
            Stroke::Held if self.leaves(key, now) => Typed::Leave,
            Stroke::Held => Typed::Ours(None),
        }
    }
}
