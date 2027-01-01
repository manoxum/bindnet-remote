//! A conversa cifrada entre o ajudante e quem vê. Contadores estritos nos dois sentidos: uma mensagem a
//! menos, repetida ou mexida acaba com a sessão. Sem isto, o agente podia retirar pedaços e deixar o nome de
//! um pedido por cima de outro.
use std::time::{Duration, Instant};

use ring::aead::{Aad, LessSafeKey, Nonce};

use super::SEALED;
use super::pulse::Pulse;
use crate::{Mode, Refused};

const HEAD: usize = 1 + 8 + 8;
const TAG: usize = 16;
/// O maior conteúdo do ajudante para quem vê: uma imagem segue em pedaços.
pub const MAX_PIECE: usize = 32 * 1024;
/// O maior conteúdo para o ajudante. Vai sempre do mesmo tamanho: nem ele lê outros, nem o agente distingue um
/// clique de um sinal.
pub const MAX_REPLY: usize = 31;
/// Sem prova de que o outro lado está vivo durante isto, a sessão acabou. Cada lado manda um sinal, mesmo vazio,
/// pelo menos quatro vezes por segundo.
pub const VIEW_SILENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Helper,
    Viewer,
}

pub struct Channel {
    /// Enviar e receber. Largam-se ao fechar.
    keys: Option<(LessSafeKey, LessSafeKey)>,
    role: Role,
    sent: u64,
    received: u64,
    started: Instant,
    pulse: Pulse,
}

impl Channel {
    /// `started`, no ajudante, é quando o UAC apareceu: a conversa não dura mais do que ele. Em quem vê, acaba
    /// pelo silêncio logo que o ajudante a feche.
    pub(super) fn new(role: Role, seal: LessSafeKey, open: LessSafeKey, started: Instant, now: Instant) -> Self {
        Self { keys: Some((seal, open)), role, sent: 0, received: 0, started, pulse: Pulse::new(now) }
    }

    pub fn alive(&self, now: Instant) -> Result<(), Refused> {
        if self.keys.is_none() {
            return Err(Refused::Closed);
        }
        let over = now.duration_since(self.started) >= Mode::Prompt.life() || self.pulse.silence(now) >= VIEW_SILENCE;
        if over { Err(Refused::Expired) } else { Ok(()) }
    }

    /// A última mensagem recebida foi escrita, no máximo, há este tempo: lê-se logo a seguir a cada `open`. É por
    /// aqui que se recusa um clique guardado pelo agente. `None`: não se sabe, e também se recusa.
    pub fn lag(&self, now: Instant) -> Option<Duration> {
        self.pulse.lag(now)
    }

    pub fn close(&mut self) {
        self.keys = None;
    }

    /// Cifra-se cada pedaço só quando vai sair: leva a última mensagem recebida, e em fila envelhecia.
    pub fn seal(&mut self, content: &[u8], now: Instant) -> Result<Vec<u8>, Refused> {
        self.usable(now)?;
        let mut body = match self.role {
            Role::Helper if content.len() <= MAX_PIECE => content.to_vec(),
            Role::Viewer if content.len() <= MAX_REPLY => {
                let mut body = vec![content.len() as u8];
                body.extend_from_slice(content);
                body.resize(1 + MAX_REPLY, 0);
                body
            }
            _ => return Err(Refused::Malformed),
        };
        let (seal, _) = self.keys.as_ref().ok_or(Refused::Closed)?;
        self.sent += 1;
        let head = head(self.sent, self.received);
        if seal.seal_in_place_append_tag(nonce(self.sent), Aad::from(head), &mut body).is_err() {
            self.close();
            return Err(Refused::Closed);
        }
        self.pulse.sent(self.sent, now);
        Ok([&head[..], &body].concat())
    }

    /// Qualquer recusa fecha: o agente pode cortar a conversa, mas não escolher o que dela passa.
    pub fn open(&mut self, message: &[u8], now: Instant) -> Result<Vec<u8>, Refused> {
        self.usable(now)?;
        let content = self.check(message).and_then(|content| self.usable(now).map(|()| content));
        content.inspect_err(|_| self.close())
    }

    /// Como `alive`, e acabado o prazo larga as chaves.
    fn usable(&mut self, now: Instant) -> Result<(), Refused> {
        self.alive(now).inspect_err(|_| self.close())
    }

    fn check(&mut self, message: &[u8]) -> Result<Vec<u8>, Refused> {
        let fits = match self.role {
            Role::Helper => message.len() == HEAD + 1 + MAX_REPLY + TAG,
            Role::Viewer => (HEAD + TAG..=HEAD + MAX_PIECE + TAG).contains(&message.len()),
        };
        if !fits || message[0] != SEALED {
            return Err(Refused::Malformed);
        }
        let (said, body) = message.split_at(HEAD);
        let number = |from: usize| said[from..from + 8].iter().fold(0u64, |all, byte| all << 8 | u64::from(*byte));
        let next = self.received + 1;
        if number(1) != next {
            return Err(if number(1) < next { Refused::Repeated } else { Refused::Gap });
        }
        let (_, open) = self.keys.as_ref().ok_or(Refused::Closed)?;
        let mut body = body.to_vec();
        let length = open.open_in_place(nonce(next), Aad::from(said), &mut body).map_err(|_| Refused::Signature)?.len();
        body.truncate(length);
        if !self.pulse.heard(number(9), self.sent) {
            return Err(Refused::Malformed);
        }
        self.received = next;
        if self.role == Role::Helper {
            let length = usize::from(body.remove(0));
            if length > MAX_REPLY || body[length..].iter().any(|byte| *byte != 0) {
                return Err(Refused::Malformed);
            }
            body.truncate(length);
        }
        Ok(body)
    }
}

/// O número desta mensagem e o da última recebida.
fn head(number: u64, received: u64) -> [u8; HEAD] {
    let mut head = [SEALED; HEAD];
    head[1..9].copy_from_slice(&number.to_be_bytes());
    head[9..].copy_from_slice(&received.to_be_bytes());
    head
}

/// Cada sentido tem a sua chave, nova em cada sessão: o número nunca se repete com a mesma.
fn nonce(number: u64) -> Nonce {
    let mut bytes = [0; 12];
    bytes[4..].copy_from_slice(&number.to_be_bytes());
    Nonce::assume_unique_for_key(bytes)
}
