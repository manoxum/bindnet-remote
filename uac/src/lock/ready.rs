//! O lado do ajudante: uma oferta serve um só PIN, de quem está autorizado a desbloquear.
use std::time::Instant;

use ring::aead::{Aad, LessSafeKey};

use super::pin::{self, Pin, Wiped};
use super::{ASK, ASK_BODY, ASK_HEAD, ASK_SIZE, ASKED, Attempts, KEYS, OFFER, OFFER_LIFE, OFFERED, REPLY, TAG, VERSION, nonce, part};
use crate::Refused;
use crate::helper::{BAD_LIMIT, MAX_CONTROLLERS};
use crate::identity::{Identity, PublicKey, verify};
use crate::view::keys::Ephemeral;

pub struct Ready {
    message: Vec<u8>,
    number: u8,
    /// Gasta-se no primeiro pedido bom.
    ephemeral: Option<Ephemeral>,
    authorized: Vec<PublicKey>,
    made: Instant,
    bad: u32,
}

/// Por onde se diz como correu. Uma só vez.
pub struct Answer(LessSafeKey);

impl Ready {
    /// `authorized` são só os que podem **desbloquear**: nem os do UAC nem os da borda servem. Larga-se ao desbloquear.
    pub fn new(identity: &Identity, mut authorized: Vec<PublicKey>, attempts: Attempts, now: Instant) -> Result<Self, Refused> {
        let number = attempts.next()?;
        let ephemeral = Ephemeral::new().ok_or(Refused::Closed)?;
        let mut message = vec![OFFER, VERSION, number];
        message.extend_from_slice(&identity.public());
        message.extend_from_slice(&ephemeral.public);
        let signature = identity.sign(OFFERED, &[&message]);
        message.extend_from_slice(&signature);
        authorized.truncate(MAX_CONTROLLERS);
        Ok(Self { message, number, ephemeral: Some(ephemeral), authorized, made: now, bad: 0 })
    }

    /// O que se manda a quem controla.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Quem pediu, o PIN e por onde se responde. A tentativa conta logo: quem chama guarda `attempts` **antes** de escrever o PIN.
    pub fn accept(&mut self, ask: &[u8], attempts: &mut Attempts, now: Instant) -> Result<(PublicKey, Pin, Answer), Refused> {
        if self.bad >= BAD_LIMIT || self.ephemeral.is_none() {
            return Err(Refused::Closed);
        }
        if now.duration_since(self.made) >= OFFER_LIFE {
            self.ephemeral = None;
            return Err(Refused::Expired);
        }
        let (who, public) = self.check(ask).inspect_err(|_| self.bad += 1)?;
        let ephemeral = self.ephemeral.take().ok_or(Refused::Closed)?;
        attempts.spend(self.number)?;
        let keys = ephemeral.agree(&public, KEYS, [&self.message, &ask[..ASK_HEAD]])?;
        let mut body = Wiped::<{ pin::SIZE + TAG }>::new();
        body.0.copy_from_slice(&ask[ASK_HEAD..ASK_BODY]);
        let open = keys.to_helper.open_in_place(nonce(), Aad::empty(), body.0.as_mut_slice()).map_err(|_| Refused::Signature)?;
        let pin = Pin::read(open).ok_or(Refused::Malformed)?;
        Ok((who, pin, Answer(keys.to_viewer)))
    }

    fn check(&self, ask: &[u8]) -> Result<(PublicKey, [u8; 32]), Refused> {
        if ask.len() != ASK_SIZE || ask[..2] != [ASK, VERSION] {
            return Err(Refused::Malformed);
        }
        let (body, signature) = ask.split_at(ASK_BODY);
        let who = part(body, 2).ok_or(Refused::Malformed)?;
        if !self.authorized.contains(&who) || !verify(&who, ASKED, &[&self.message, body], signature) {
            return Err(Refused::Signature);
        }
        Ok((who, part(body, 34).ok_or(Refused::Malformed)?))
    }
}

impl Answer {
    /// Só se desbloqueou ou não: porquê, não se diz.
    pub fn say(self, unlocked: bool) -> Result<Vec<u8>, Refused> {
        let mut body = vec![u8::from(unlocked)];
        self.0.seal_in_place_append_tag(nonce(), Aad::empty(), &mut body).map_err(|_| Refused::Closed)?;
        Ok([&[REPLY, VERSION], &body[..]].concat())
    }
}
