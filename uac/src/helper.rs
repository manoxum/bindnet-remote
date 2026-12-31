//! O lado que injeta. Uma sessão por aparecimento do UAC (um `consent.exe`); quem a usa volta a
//! conferir `may_inject` antes de cada gesto aceite.
use std::time::{Duration, Instant};

use ring::rand::{SecureRandom, SystemRandom};

use crate::identity::{PublicKey, verify};
use crate::{CHALLENGE, GESTURE, GESTURE_SIZE, Gesture, Refused};

/// O UAC desiste aos dois minutos.
pub const SESSION_LIFE: Duration = Duration::from_secs(120);
/// Logo que o UAC aparece nada se carrega: um clique que já vinha a caminho não o aprova.
pub const GRACE: Duration = Duration::from_millis(800);
pub const MAX_CONTROLLERS: usize = 8;
const BAD_LIMIT: u32 = 16;

pub struct Helper {
    session: [u8; 16],
    started: Instant,
    authorized: Vec<PublicKey>,
    /// Quem fez o primeiro gesto válido: os outros ficam de fora desta sessão.
    controller: Option<PublicKey>,
    received: u64,
    bad: u32,
}

impl Helper {
    /// `authorized` vem de HKLM. Devolve a sessão e o desafio a enviar.
    pub fn start(mut authorized: Vec<PublicKey>, now: Instant) -> Option<(Self, Vec<u8>)> {
        authorized.truncate(MAX_CONTROLLERS);
        let mut session = [0; 16];
        SystemRandom::new().fill(&mut session).ok()?;
        let mut challenge = vec![CHALLENGE];
        challenge.extend_from_slice(&session);
        Some((Self { session, started: now, authorized, controller: None, received: 0, bad: 0 }, challenge))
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
        if now.duration_since(self.started) >= SESSION_LIFE { Err(Refused::Expired) } else { Ok(()) }
    }

    /// A assinatura primeiro, depois a repetição e só então o conteúdo.
    pub fn gesture(&mut self, message: &[u8], now: Instant) -> Result<Gesture, Refused> {
        self.alive(now)?;
        let result = self.check(message, now);
        // Só o que um controlador honesto nunca manda conta contra a sessão: um clique cedo ou
        // uma mensagem fora de ordem, na troca de canal, não.
        self.bad += u32::from(matches!(result, Err(Refused::Malformed | Refused::Session | Refused::Signature)));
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
        let allowed = match &self.controller {
            Some(key) => std::slice::from_ref(key),
            None => &self.authorized,
        };
        let key = *allowed.iter().find(|key| verify(key, "gesture", &[signed], signature)).ok_or(Refused::Signature)?;
        let sequence = u64::from_be_bytes(signed[17..25].try_into().map_err(|_| Refused::Malformed)?);
        if sequence <= self.received {
            return Err(Refused::Repeated);
        }
        let gesture = Gesture::decode(&signed[25..]).ok_or(Refused::Malformed)?;
        (self.controller, self.received) = (Some(key), sequence);
        if gesture.presses() && now.duration_since(self.started) < GRACE {
            return Err(Refused::TooSoon);
        }
        Ok(gesture)
    }
}
