//! Uma conversa do lado do ajudante, do pedido ao resultado, com uma só oferta aberta: a mais recente.
use std::time::Instant;

use super::{ASK, Attempted, Attempts, Outcome, Pin, Ready, request};
use crate::identity::{Identity, PublicKey};

/// Onde se guardam as tentativas e quem escreve no Windows.
pub trait Keeper {
    fn authorized(&self) -> Vec<PublicKey>;
    fn attempts(&self) -> Attempts;
    /// Lê, muda e guarda. `None`: não ficou guardado.
    fn change<T>(&mut self, change: impl FnOnce(&mut Attempts) -> T) -> Option<T>;
    fn attempt(&mut self, who: &PublicKey, pin: Pin) -> Attempted;
}

/// O que o agente ouve do canal, que só existe com a sessão bloqueada e alguém autorizado a abri-la.
#[derive(Debug)]
pub enum Heard {
    Open,
    /// A cada mensagem, por ordem; vazia: não se aceitou.
    Answer(Vec<u8>),
    Closed,
}

pub struct Desk<K> {
    identity: Identity,
    ready: Option<Ready>,
    pub keeper: K,
}

impl<K: Keeper> Desk<K> {
    pub fn new(identity: Identity, keeper: K) -> Self {
        Self { identity, ready: None, keeper }
    }

    /// O que se responde. Vazio: não se aceitou, sem dizer porquê; quem controla pede outra oferta.
    pub fn hear(&mut self, message: &[u8], now: Instant) -> Vec<u8> {
        match message.first() {
            Some(&request::MARK) => self.offer(message, now),
            Some(&ASK) => self.open(message, now),
            _ => None,
        }
        .unwrap_or_default()
    }

    fn offer(&mut self, request: &[u8], now: Instant) -> Option<Vec<u8>> {
        let authorized = self.keeper.authorized();
        if authorized.is_empty() {
            return None;
        }
        let ready = Ready::new(&self.identity, authorized, self.keeper.attempts(), request, now).ok()?;
        Some(self.ready.insert(ready).message().to_vec())
    }

    fn open(&mut self, ask: &[u8], now: Instant) -> Option<Vec<u8>> {
        let ready = self.ready.as_mut()?;
        // Guarda-se antes de escrever: sem conseguir, perde-se aqui o PIN e não se escreve.
        let (who, pin, mut answer) = self.keeper.change(|attempts| ready.accept(ask, attempts, now))?.ok()?;
        // Pode ter sido retirado depois da oferta.
        let done = if self.keeper.authorized().contains(&who) {
            self.keeper.attempt(&who, pin)
        } else {
            drop(pin);
            Attempted { outcome: Outcome::Untried, ours: false }
        };
        // Se isto não se guardar, fica gasta.
        match done.outcome {
            Outcome::Untried => _ = self.keeper.change(|attempts| answer.give_back(attempts)),
            // As seguidas ficam: a cara ou o dedo do dono podem ter aberto com um PIN errado a meio.
            Outcome::Opened if done.ours => _ = self.keeper.change(Attempts::opened),
            Outcome::Opened => _ = self.keeper.change(Attempts::unlocked),
            Outcome::Wrong => {}
        }
        answer.say(done.outcome).ok()
    }
}

#[cfg(test)]
mod tests;
