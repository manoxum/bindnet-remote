//! Um pedido que não se pode mostrar, ou de que não se sabe o fim: diz-se porquê, em vez de só desaparecer.
use std::time::Instant;

use super::super::scene::{Button, Look, Press, Scene, Size, Tone};
use super::super::veil::SHIELD;
use super::{Ask, LASTS};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Trouble {
    /// A identidade do outro computador não é a que se fixou: nada do que viesse dele se pode mostrar.
    Unconfirmed,
    /// A pessoa respondeu e o sinal parou antes de se saber o que deu.
    Unknown,
}

impl Ask {
    /// Há alguma coisa a dizer, com imagem ou sem ela.
    pub fn busy(&self) -> bool {
        self.open() || self.trouble.is_some()
    }

    pub(super) fn fail(&mut self, trouble: Trouble, now: Instant) {
        self.reset();
        (self.trouble, self.since) = (Some(trouble), Some(now));
    }

    /// A pessoa leu.
    pub fn understood(&mut self) {
        if !self.open() {
            self.trouble = None;
        }
    }

    /// O outro computador já não tem nada à frente: não há o que confirmar. Não saber o resultado continua a importar.
    pub fn nothing_there(&mut self) {
        if self.trouble == Some(Trouble::Unconfirmed) {
            self.trouble = None;
        }
    }

    /// O pedido que não se confirmou já acabou de certeza.
    pub fn expire(&mut self, now: Instant) {
        if self.since.is_some_and(|since| (now - since).as_secs_f64() >= LASTS) {
            self.nothing_there();
        }
    }

    /// Não cabe sem ficar ilegível: daqui não se responde ao que não se lê.
    pub(super) fn too_large(&self, there: &str) -> Scene {
        Scene {
            size: Size::Sheet,
            ring: None,
            tone: Tone::Warn,
            still: false,
            alone: false,
            badge: Some(SHIELD),
            clock: None,
            title: "O pedido não cabe aqui".into(),
            note: format!("Ficava pequeno demais para se ler. Responda no {there}."),
            buttons: vec![Button { label: "Respondo lá", press: Press::There, look: Look::Plain, ready: true }],
            ask: None,
        }
    }

    pub(super) fn troubled(&self, there: &str) -> Option<Scene> {
        let button = |label, press, look| vec![Button { label, press, look, ready: true }];
        let (tone, title, note, mut buttons) = match self.trouble? {
            Trouble::Unconfirmed => (
                Tone::Bad,
                "Não dá para confirmar",
                format!("A identidade do {there} mudou. Responda lá, ou autorize outra vez."),
                button("Respondo lá", Press::There, Look::Plain),
            ),
            Trouble::Unknown => (
                Tone::Warn,
                "Não se sabe o resultado",
                format!("O sinal parou a meio. Veja no {there} se ficou autorizado."),
                button("Percebi", Press::Understood, Look::Main),
            ),
        };
        if self.linkable && self.trouble == Some(Trouble::Unconfirmed) {
            buttons.push(Button { label: "Autorizar outra vez", press: Press::Link, look: Look::Plain, ready: true });
        }
        Some(Scene {
            size: Size::Sheet,
            ring: None,
            tone,
            still: true,
            alone: false,
            badge: Some("\u{e946}"),
            clock: None,
            title: title.into(),
            note,
            buttons,
            ask: None,
        })
    }
}
