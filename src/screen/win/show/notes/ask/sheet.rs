//! O que a doca mostra de um pedido de UAC.
use std::rc::Rc;
use std::time::Instant;

use super::super::scene::{Button, Look, Press, Ring, Scene, Size, Tone};
use super::{Ask, LASTS, Phase};

/// Uma imagem do pedido, pronta a pintar.
pub struct Shot {
    /// Próprio desta janela: os números recomeçam em cada conversa.
    pub id: usize,
    pub(super) number: u32,
    pub size: (i32, i32),
    pub(super) word: String,
    /// Azul, verde, vermelho e um byte sem uso.
    pub pixels: Vec<u8>,
}

/// O que a cena leva do pedido.
#[derive(Clone)]
pub struct Sheet {
    pub shot: Rc<Shot>,
    /// Um clique na imagem conta.
    pub armed: bool,
}

impl PartialEq for Sheet {
    fn eq(&self, other: &Sheet) -> bool {
        (self.shot.id, self.armed) == (other.shot.id, other.armed)
    }
}

/// Não se escreve o que um pedido mostra.
impl std::fmt::Debug for Sheet {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "Sheet({})", self.shot.id)
    }
}

impl Sheet {
    pub fn proof(&self) -> String {
        format!("Confirmado  ·  {}", self.shot.word)
    }
}

impl Ask {
    pub fn scene(&self, there: &str, now: Instant) -> Option<Scene> {
        let Some(shot) = self.shot.clone() else { return self.troubled(there) };
        if self.cramped {
            return Some(self.too_large(there));
        }
        let (armed, arming) = (self.phase == Phase::Armed, self.arming());
        let gone = self.since.map_or(0.0, |since| (now - since).as_secs_f64().floor());
        let note = match () {
            () if self.local && armed => format!("Alguém está a mexer no {there}. Daqui só pode recusar, com a tecla Esc."),
            () if self.local => format!("Alguém está a mexer no {there}. Para recusar daqui, carregue em «Responder» e depois na tecla Esc."),
            () if self.moving => "O pedido ainda estava a mudar. Confira-o e tente outra vez com o rato; a Esc recusa.".into(),
            () if self.again => format!("Não contou. Veja o pedido no {there} outra vez e responda com calma."),
            () if armed => format!("Carregue em «Sim» ou «Não». Pedido no {there}."),
            () => format!("Pedido no {there}."),
        };
        let mut buttons = vec![Button { label: "Respondo lá", press: Press::There, look: Look::Plain, ready: true }];
        if !armed {
            let label = if arming { "Um instante…" } else { "Responder" };
            buttons.insert(0, Button { label, press: Press::Answer, look: Look::Main, ready: !arming && self.painted.is_some() });
        }
        Some(Scene {
            size: Size::Sheet,
            ring: Some(if arming { Ring::Spin } else { Ring::Part((1.0 - gone / LASTS).max(0.0)) }),
            tone: Tone::Plain,
            still: false,
            alone: arming,
            badge: None,
            clock: None,
            title: if self.local {
                "Responda no outro computador"
            } else if armed {
                "Responda no pedido"
            } else {
                "Permitir este pedido?"
            }
            .into(),
            note,
            buttons,
            ask: Some(Sheet { shot, armed: armed && !self.local }),
        })
    }
}
