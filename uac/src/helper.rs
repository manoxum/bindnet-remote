//! O lado que injeta. Uma sessão por aparecimento do UAC (um `consent.exe`) ou de uma janela de
//! administrador; quem a usa volta a conferir `Mode::may_inject` antes de cada gesto aceite.
use std::time::Instant;

use ring::rand::{SecureRandom, SystemRandom};

use crate::identity::{PublicKey, verify};
use crate::{GESTURE, GESTURE_SIZE, Gesture, Mode, Refused};

pub const MAX_CONTROLLERS: usize = 8;
pub(crate) const BAD_LIMIT: u32 = 16;

pub struct Helper {
    mode: Mode,
    session: [u8; 16],
    started: Instant,
    authorized: Vec<PublicKey>,
    /// Quem fez o primeiro gesto válido: os outros ficam de fora desta sessão.
    controller: Option<PublicKey>,
    /// O fluxo do primeiro gesto; de outro, mesmo bem assinado, recomeça-se.
    stream: Option<[u8; 8]>,
    received: u64,
    bad: u32,
}

impl Helper {
    /// `authorized` vem de HKLM. Devolve a sessão e o desafio a enviar.
    pub fn start(mode: Mode, mut authorized: Vec<PublicKey>, now: Instant) -> Option<(Self, Vec<u8>)> {
        authorized.truncate(MAX_CONTROLLERS);
        let mut session = [0; 16];
        SystemRandom::new().fill(&mut session).ok()?;
        let mut challenge = vec![mode.mark()];
        challenge.extend_from_slice(&session);
        Some((Self { mode, session, started: now, authorized, controller: None, stream: None, received: 0, bad: 0 }, challenge))
    }

    /// Quem controla esta sessão, para o registo.
    pub fn controller(&self) -> Option<PublicKey> {
        self.controller
    }

    /// Ainda aceita alguma coisa.
    pub fn alive(&self, now: Instant) -> Result<(), Refused> {
        if self.bad >= BAD_LIMIT {
            return Err(Refused::Closed);
        }
        if now.duration_since(self.started) >= self.mode.life() { Err(Refused::Expired) } else { Ok(()) }
    }

    /// A assinatura primeiro, depois a repetição e só então o conteúdo.
    pub fn gesture(&mut self, message: &[u8], now: Instant) -> Result<Gesture, Refused> {
        self.alive(now)?;
        let result = self.check(message, now);
        // Só o que um controlador honesto nunca manda conta contra a sessão: um clique cedo, uma
        // mensagem da sessão anterior ou fora de ordem, na troca de canal, não.
        self.bad += u32::from(matches!(result, Err(Refused::Malformed | Refused::Signature)));
        result
    }

    fn check(&mut self, message: &[u8], now: Instant) -> Result<Gesture, Refused> {
        if message.len() != GESTURE_SIZE || message[0] != GESTURE {
            return Err(Refused::Malformed);
        }
        if message[1..17] != self.session {
            return Err(Refused::Session);
        }
        let (signed, signature) = message.split_at(message.len() - 64);
        let valid = |key: &&PublicKey| verify(key, self.mode.domain(), &[signed], signature);
        // Quem já controla primeiro: é o caso de quase todos os gestos.
        let key = *self.controller.iter().chain(&self.authorized).find(valid).ok_or(Refused::Signature)?;
        if self.controller.is_some_and(|controller| controller != key) {
            return Err(Refused::Busy);
        }
        let sequence = u64::from_be_bytes(signed[25..33].try_into().map_err(|_| Refused::Malformed)?);
        let stream: [u8; 8] = signed[17..25].try_into().map_err(|_| Refused::Malformed)?;
        if self.stream.is_some_and(|known| known != stream) {
            return Err(Refused::Gap);
        }
        if sequence <= self.received {
            return Err(Refused::Repeated);
        }
        if sequence != self.received + 1 {
            return Err(Refused::Gap);
        }
        // Conta mesmo que se recuse a seguir: é autêntico e não falta nenhum.
        (self.controller, self.stream, self.received) = (Some(key), Some(stream), sequence);
        let gesture = Gesture::decode(&signed[33..]).ok_or(Refused::Malformed)?;
        if !self.mode.takes(&gesture) {
            return Err(Refused::Mode);
        }
        if gesture.presses() && now.duration_since(self.started) < self.mode.grace() {
            return Err(Refused::TooSoon);
        }
        Ok(gesture)
    }
}

/// Para o agente da pessoa, que não decide nada: saber cedo se quem assinou está nesta lista.
pub fn signed_by(mode: Mode, authorized: &[PublicKey], message: &[u8]) -> bool {
    message.len() == GESTURE_SIZE && {
        let (signed, signature) = message.split_at(message.len() - 64);
        authorized.iter().any(|key| verify(key, mode.domain(), &[signed], signature))
    }
}
