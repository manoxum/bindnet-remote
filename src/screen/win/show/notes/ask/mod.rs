//! Um pedido de UAC que se vê e se responde aqui: o que se mostra e quando conta o que a pessoa faz. Puro, sem janelas.
//! As esperas são as do ajudante com folga (`uac/src/view/answer.rs`): o que aqui passar, lá também serve.
use std::rc::Rc;
use std::time::{Duration, Instant};

use bindnet_uac::{Key, view::Reply};

use crate::wire::pane::Pane;

mod heard;
pub mod layout;
pub mod paint;
mod sheet;
#[cfg(test)]
pub mod tests;
mod trouble;

pub use sheet::{Sheet, Shot};
use trouble::Trouble;

/// De «Responder» até contar, em milissegundos; e depois de a imagem mudar ou de um clique.
pub const ARMS: u32 = 950;
const SETTLES: Duration = Duration::from_millis(400);
/// O que o Windows espera por uma resposta, em segundos.
const LASTS: f64 = 120.0;
/// A Esc premida mais do que isto é para sair da projeção, e não uma resposta.
const TAP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    /// Só se vê.
    #[default]
    Seen,
    Arming,
    Armed,
}

#[derive(Default)]
pub struct Ask {
    shot: Option<Rc<Shot>>,
    phase: Phase,
    made: usize,
    since: Option<Instant>,
    /// Quando esta imagem ficou à vista inteira; até lá não se responde a nada.
    painted: Option<Instant>,
    acted: Option<Instant>,
    key: Option<(Key, usize, Instant)>,
    /// O último gesto não contou.
    again: bool,
    /// Sem imagem: o que correu mal.
    trouble: Option<Trouble>,
}

impl Ask {
    pub fn open(&self) -> bool {
        self.shot.is_some()
    }

    pub fn take(&mut self, pane: Pane, now: Instant) {
        match pane {
            Pane::Picture { number, width, height, word, pixels } => {
                let size = (i32::from(width), i32::from(height));
                // Os botões mudaram de sítio: a espera recomeça, como lá.
                if self.phase == Phase::Armed && self.shot.as_ref().is_some_and(|before| before.size != size) {
                    self.phase = Phase::Arming;
                }
                self.made += 1;
                let pixels = pixels.as_chunks::<3>().0.iter().flat_map(|[blue, green, red]| [*blue, *green, *red, 0]).collect();
                self.shot = Some(Rc::new(Shot { id: self.made, number, size, word, pixels }));
                (self.painted, self.trouble) = (None, None);
                self.since.get_or_insert(now);
            }
            Pane::Again => (self.again, self.painted) = (self.open(), self.painted.map(|_| now)),
            Pane::Identity => self.fail(Trouble::Unconfirmed, now),
            Pane::Unknown => self.fail(Trouble::Unknown, now),
            // O que correu mal antes não desaparece por o pedido ter acabado.
            Pane::Gone if self.trouble.is_some() => {}
            Pane::Gone => *self = Ask { made: self.made, ..Ask::default() },
        }
    }

    /// Esta imagem está no monitor, inteira: diz-se uma vez.
    pub fn painted(&mut self, id: usize, now: Instant) -> Option<Reply> {
        let shot = self.shot.as_ref().filter(|shot| shot.id == id && self.painted.is_none())?;
        self.painted = Some(now);
        Some(Reply::Shown(shot.number))
    }

    /// «Responder».
    pub fn arm(&mut self) -> Option<Reply> {
        let shot = self.shot.as_ref().filter(|_| self.phase == Phase::Seen && self.painted.is_some())?;
        (self.phase, self.again) = (Phase::Arming, false);
        Some(Reply::Arm(shot.number))
    }

    pub fn arming(&self) -> bool {
        self.phase == Phase::Arming
    }

    /// Passou a espera. Com uma imagem nova por mostrar, conta-se outra vez a partir dela.
    pub fn armed(&mut self) {
        if self.arming() && self.painted.is_some() {
            self.phase = Phase::Armed;
        }
    }

    /// Carregou-se e largou-se neste ponto da imagem.
    pub fn click(&mut self, id: usize, (x, y): (u16, u16), now: Instant) -> Option<Reply> {
        let number = self.answers(id, now, true)?;
        Some(Reply::Click(number, x, y))
    }

    /// A tecla é do pedido, e não do outro computador; `repeated`: já vinha premida de trás. `true` se a mantiveram para sair.
    pub fn key_down(&mut self, key: Key, repeated: bool, now: Instant) -> bool {
        let Some(shot) = &self.shot else { return false };
        if !repeated {
            self.key = Some((key, shot.id, now));
        }
        self.key.is_some_and(|(held, _, since)| (held, key) == (Key::Escape, Key::Escape) && now - since >= 3 * TAP)
    }

    pub fn key_up(&mut self, key: Key, now: Instant) -> Option<Reply> {
        let (_, id, _) = self.key.take_if(|(held, ..)| *held == key).filter(|(.., since)| now - *since < TAP)?;
        // Recusar nunca faz mal: a Esc não espera que a imagem assente.
        Some(Reply::Press(self.answers(id, now, key != Key::Escape)?, key))
    }

    /// As três teclas são do pedido.
    pub fn holds_keys(&self) -> bool {
        self.open() && self.phase == Phase::Armed
    }

    fn answers(&mut self, id: usize, now: Instant, settled: bool) -> Option<u32> {
        let shot = self.shot.as_ref().filter(|shot| shot.id == id && self.phase == Phase::Armed)?;
        let long = |at: Instant| now.saturating_duration_since(at) >= SETTLES;
        if !self.painted.is_some_and(|at| !settled || long(at)) || !self.acted.is_none_or(long) {
            return None;
        }
        (self.acted, self.again) = (Some(now), false);
        Some(shot.number)
    }
}
