//! Um pedido de UAC que se vê e se responde aqui: o que se mostra e quando conta o que a pessoa faz. Puro, sem janelas.
//! As esperas são as do ajudante com folga (`uac/src/view/answer.rs`): o que aqui passar, lá também serve.
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::wire::pane::Pane;

mod hand;
mod heard;
pub mod layout;
pub mod paint;
mod sheet;
mod still;
#[cfg(test)]
pub mod tests;
mod trouble;
mod wait;

use hand::{Held, SLOWER, SLOWEST};
pub use sheet::{Sheet, Shot};
use still::Still;
use trouble::Trouble;

/// De «Responder» até contar, em milissegundos: os 800 do ajudante e a idade que uma resposta possa ter.
pub const ARMS: u32 = 1300;
/// O que o Windows espera por uma resposta, em segundos.
const LASTS: f64 = 120.0;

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
    /// Se daqui se pode pedir para ligar outra vez.
    pub linkable: bool,
    shot: Option<Rc<Shot>>,
    phase: Phase,
    made: usize,
    since: Option<Instant>,
    /// Quando esta imagem ficou à vista inteira; até lá não se responde a nada.
    painted: Option<Instant>,
    acted: Option<Instant>,
    /// Já se disse ao ajudante que se viu.
    told: bool,
    /// A espera recomeça quando esta imagem se vir; ou já passou, e só falta vê-la.
    restart: bool,
    due: bool,
    still: Still,
    touched: Option<usize>,
    keys: Vec<Held>,
    /// O que se junta às esperas numa ligação lenta.
    slack: Duration,
    /// A imagem não cabe na doca sem ficar ilegível.
    cramped: bool,
    /// O último gesto não contou.
    again: bool,
    /// Nem chegou a sair daqui: a imagem ainda mudava.
    moving: bool,
    /// Alguém mexeu no outro computador: daqui só se recusa, até este pedido fechar.
    local: bool,
    /// Sem imagem: o que correu mal.
    trouble: Option<Trouble>,
}

impl Ask {
    pub fn open(&self) -> bool {
        self.shot.is_some()
    }

    pub fn take(&mut self, pane: Pane, now: Instant) {
        match pane {
            Pane::Picture { number, age, width, height, word, pixels } => {
                let size = (i32::from(width), i32::from(height));
                // Os botões mudaram de sítio: a espera recomeça, como lá.
                if self.phase != Phase::Seen && self.size() != Some(size) {
                    (self.phase, self.restart, self.due) = (Phase::Arming, true, false);
                }
                // O tempo é o deste pedido: nem o de outro que correu mal, nem de novo se a ligação caiu e voltou.
                if self.shot.is_none() {
                    self.since = now.checked_sub(Duration::from_secs(age.into())).or(Some(now));
                }
                self.made += 1;
                let pixels = pixels.as_chunks::<3>().0.iter().flat_map(|[blue, green, red]| [*blue, *green, *red, 0]).collect();
                let shot = Shot { id: self.made, number, size, word, pixels };
                self.still.arrived(self.shot.as_deref(), &shot);
                self.shot = Some(Rc::new(shot));
                (self.painted, self.told, self.touched, self.trouble) = (None, false, None, None);
            }
            Pane::Again if self.open() => {
                (self.again, self.moving, self.slack) = (true, false, (self.slack + SLOWER).min(SLOWEST));
                self.still.forget();
                if self.painted.is_some() {
                    self.still.seen(now);
                }
            }
            Pane::Again => {}
            Pane::Local => (self.local, self.touched) = (self.open(), None),
            Pane::Identity => self.fail(Trouble::Unconfirmed, now),
            Pane::Unknown => self.fail(Trouble::Unknown, now),
            // O que correu mal antes não desaparece por o pedido ter acabado.
            Pane::Gone if self.trouble.is_some() => {}
            Pane::Gone => {
                // A última resposta contou: a ligação já não é tão lenta.
                if self.acted.is_some() && !self.again {
                    self.slack = self.slack.saturating_sub(SLOWER);
                }
                self.reset();
            }
        }
    }

    /// As teclas ainda premidas continuam a ser daqui: se não, a repetição delas chegava lá como nova.
    fn reset(&mut self) {
        *self = Ask { linkable: self.linkable, made: self.made, slack: self.slack, keys: std::mem::take(&mut self.keys), ..Ask::default() };
    }
}
