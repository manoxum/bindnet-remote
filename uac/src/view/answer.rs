//! O que quem vê responde, e quando conta. Um clique só vale para a imagem que a pessoa viu: o ajudante volta a olhar
//! para o pedido inteiro, e se alguma coisa mudou não carrega.
use std::time::{Duration, Instant};

mod reply;
mod settle;

pub use reply::Reply;

use settle::Settle;

use super::picture::{Look, Picture, Prompt, pieces};
use crate::{Key, Mode, Refused};

/// Um clique pode ter, no máximo, esta idade.
const FRESH: Duration = Duration::from_millis(1500);
/// Entre dois: um duplo clique não responde duas vezes.
const APART: Duration = Duration::from_millis(300);

/// O que o ajudante faz com uma resposta.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// Carregar neste ponto da janela do pedido.
    Click(u16, u16),
    Press(Key),
    /// Não conta; diz-se a quem vê, que tem uma imagem nova a caminho.
    Refuse,
    Leave,
}

/// Do lado do ajudante: o que quem vê tem à frente. Uma só por conversa, e só para um pedido: o seguinte volta a
/// exigir «Responder» e a espera.
pub struct Desk {
    prompt: Prompt,
    last: u32,
    /// A caminho: enquanto não a mostrar, não segue outra.
    sent: Option<(u32, Picture)>,
    shown: Option<(u32, Picture)>,
    settle: Option<Settle>,
    armed: Option<Instant>,
    acted: Option<Instant>,
}

impl Desk {
    pub fn new(prompt: Prompt) -> Self {
        Self { prompt, last: 0, sent: None, shown: None, settle: None, armed: None, acted: None }
    }

    /// Os pedaços a enviar; `None` se nada mudou, se a anterior ainda vai a caminho ou se é de outro pedido.
    pub fn show(&mut self, Look { prompt, picture }: Look) -> Option<Vec<Vec<u8>>> {
        let before = self.shown.as_ref().map(|(_, before)| before);
        if prompt != self.prompt || self.sent.is_some() || before == Some(&picture) {
            return None;
        }
        let all = pieces(self.last + 1, before, &picture);
        self.last += 1;
        self.sent = Some((self.last, picture));
        Some(all)
    }

    /// `lag` é a idade que a resposta pode ter (`Channel::lag`, lido logo a seguir a abri-la) e `current` capta o
    /// pedido outra vez: só se chama para um clique que de resto sirva. Com erro, a conversa fecha-se.
    pub fn hear(&mut self, content: &[u8], now: Instant, lag: Option<Duration>, current: impl FnOnce() -> Option<Look>) -> Result<Act, Refused> {
        if content.is_empty() {
            return Ok(Act::Nothing);
        }
        // As esperas contam-se até quando a resposta foi escrita, e não até chegar: retida pelo agente, um clique cedo
        // demais passava por um a tempo.
        let written = lag.filter(|lag| *lag <= FRESH).and_then(|lag| now.checked_sub(lag));
        match Reply::read(content).ok_or(Refused::Malformed)? {
            Reply::Leave => Ok(Act::Leave),
            Reply::Shown(number) => {
                let sent = self.sent.take_if(|(sent, _)| *sent == number).ok_or(Refused::Malformed)?;
                self.arrived(sent, now);
                Ok(Act::Nothing)
            }
            Reply::Arm(number) => {
                self.seen(number)?;
                self.armed.get_or_insert(now);
                Ok(Act::Nothing)
            }
            Reply::Click(number, x, y) => {
                let (width, height) = self.seen(number)?.size();
                if usize::from(x) >= width || usize::from(y) >= height {
                    return Err(Refused::Malformed);
                }
                let still = written.is_some_and(|at| self.settle.as_ref().is_some_and(|settle| settle.still_at(x, y, at)));
                Ok(self.decide(now, written, still, current, Act::Click(x, y)))
            }
            Reply::Press(number, key) => {
                self.seen(number)?;
                // Recusar nunca faz mal: a Esc não espera.
                let still = key == Key::Escape || written.is_some_and(|at| self.settle.as_ref().is_some_and(|settle| settle.still(at)));
                Ok(self.decide(now, written, still, current, Act::Press(key)))
            }
        }
    }

    /// A imagem com este número, se for mesmo a que está à frente da pessoa.
    fn seen(&self, number: u32) -> Result<&Picture, Refused> {
        self.shown.as_ref().filter(|(shown, _)| *shown == number).map(|(_, picture)| picture).ok_or(Refused::Malformed)
    }

    /// Quem vê tem esta imagem à frente. Se mudou de tamanho, os botões mudaram de sítio: «Responder» recomeça a contar.
    fn arrived(&mut self, sent: (u32, Picture), now: Instant) {
        let before = self.shown.as_ref().map(|(_, before)| before).filter(|before| before.size() == sent.1.size());
        match (&mut self.settle, before) {
            (Some(settle), Some(before)) => settle.change(&sent.1.changed(Some(before)), now),
            _ => {
                self.settle = Some(Settle::new(&sent.1, now));
                self.armed = self.armed.map(|_| now);
            }
        }
        self.shown = Some(sent);
    }

    fn decide(&mut self, now: Instant, written: Option<Instant>, still: bool, current: impl FnOnce() -> Option<Look>, act: Act) -> Act {
        let ready = written.is_some_and(|written| {
            let since = |at: Instant| written.saturating_duration_since(at);
            self.armed.is_some_and(|at| since(at) >= Mode::Prompt.grace()) && self.acted.is_none_or(|at| since(at) >= APART)
        });
        let same = |now: Look| now.prompt == self.prompt && self.shown.as_ref().is_some_and(|(_, seen)| *seen == now.picture);
        if !(ready && still && current().is_some_and(same)) {
            return Act::Refuse;
        }
        self.acted = Some(now);
        act
    }
}
