//! O lado do ajudante: oferece a visão de um UAC e aceita uma só resposta, de quem está autorizado a ver.
use std::time::Instant;

use super::channel::Role;
use super::keys::Ephemeral;
use super::{ANSWER, Channel, Hello, KEYS, OFFER};
use crate::helper::{BAD_LIMIT, MAX_CONTROLLERS};
use crate::identity::{Identity, PublicKey, verify};
use crate::{CHALLENGE_SIZE, Mode, Refused};

pub(super) const OFFERED: &str = "view offer";
pub(super) const ANSWERED: &str = "view answer";

pub struct Offer {
    message: Vec<u8>,
    session: [u8; 16],
    /// Gasta-se na primeira resposta boa.
    ephemeral: Option<Ephemeral>,
    authorized: Vec<PublicKey>,
    started: Instant,
    bad: u32,
}

impl Offer {
    /// `challenge` é o do UAC aberto, que não muda; `authorized` são só os que podem **ver**, lidos de HKLM;
    /// `started`, quando esse UAC apareceu.
    pub fn new(identity: &Identity, challenge: &[u8], mut authorized: Vec<PublicKey>, started: Instant) -> Result<Self, Refused> {
        let session = session(challenge)?;
        authorized.truncate(MAX_CONTROLLERS);
        let mut offer = Self { message: vec![], session, ephemeral: None, authorized, started, bad: 0 };
        offer.again(identity)?;
        Ok(offer)
    }

    /// Outra oferta para o mesmo UAC, depois de uma conversa cortada: chaves novas, mas o mesmo prazo e as mesmas
    /// respostas más já contadas. A conversa anterior fecha-se antes.
    pub fn again(&mut self, identity: &Identity) -> Result<(), Refused> {
        let ephemeral = Ephemeral::new().ok_or(Refused::Closed)?;
        let mut message = Hello { session: self.session, identity: identity.public(), ephemeral: ephemeral.public }.write(OFFER);
        let signature = identity.sign(OFFERED, &[&message]);
        message.extend_from_slice(&signature);
        (self.message, self.ephemeral) = (message, Some(ephemeral));
        Ok(())
    }

    /// O que se manda a quem controla.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Quem respondeu e a conversa com ele. Só depois disto se capta alguma coisa.
    pub fn accept(&mut self, answer: &[u8], now: Instant) -> Result<(PublicKey, Channel), Refused> {
        if self.bad >= BAD_LIMIT {
            return Err(Refused::Closed);
        }
        if now.duration_since(self.started) >= Mode::Prompt.life() {
            return Err(Refused::Expired);
        }
        // Antes de conferir assinaturas: repetir a resposta boa não dá trabalho a um processo SYSTEM.
        if self.ephemeral.is_none() {
            return Err(Refused::Busy);
        }
        let hello = self.check(answer);
        // Uma resposta à sessão anterior pode só ter-se atrasado: não conta.
        self.bad += u32::from(matches!(hello, Err(Refused::Malformed | Refused::Signature)));
        let hello = hello?;
        let keys = self.ephemeral.take().ok_or(Refused::Busy)?.agree(&hello.ephemeral, KEYS, [&self.message, answer])?;
        Ok((hello.identity, Channel::new(Role::Helper, keys.to_viewer, keys.to_helper, self.started, now)))
    }

    fn check(&self, answer: &[u8]) -> Result<Hello, Refused> {
        let (hello, body, signature) = Hello::read(answer, ANSWER)?;
        if hello.session != self.session {
            return Err(Refused::Session);
        }
        let known = self.authorized.contains(&hello.identity);
        if !known || !verify(&hello.identity, ANSWERED, &[&self.message, body], signature) {
            return Err(Refused::Signature);
        }
        Ok(hello)
    }
}

/// A sessão de um desafio de UAC; os outros modos não se veem.
pub(super) fn session(challenge: &[u8]) -> Result<[u8; 16], Refused> {
    if challenge.len() != CHALLENGE_SIZE || Mode::of(challenge) != Some(Mode::Prompt) {
        return Err(Refused::Mode);
    }
    challenge[1..].try_into().map_err(|_| Refused::Malformed)
}
