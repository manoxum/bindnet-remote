//! O lado do ajudante: uma oferta serve um só PIN, de quem está autorizado a desbloquear.
use std::time::Instant;

use ring::aead::{Aad, LessSafeKey};

use super::pin::{self, Pin, Wiped};
use super::{
    ASK, ASK_BODY, ASK_HEAD, ASK_SIZE, ASKED, Attempts, KEYS, OFFER, OFFER_LIFE, OFFERED, Outcome, REPLY, REQUEST_SIZE, TAG, VERSION, nonce, part, request,
};
use crate::Refused;
use crate::helper::{BAD_LIMIT, MAX_CONTROLLERS};
use crate::identity::{Identity, PublicKey, verify};
use crate::view::keys::Ephemeral;

pub struct Ready {
    message: Vec<u8>,
    left: u8,
    /// Gasta-se no primeiro pedido bom. Sem tentativas não há nenhuma.
    ephemeral: Option<Ephemeral>,
    authorized: Vec<PublicKey>,
    made: Instant,
    bad: u32,
}

/// Por onde se diz como correu. Uma só vez.
pub struct Answer {
    key: LessSafeKey,
    /// Como ficaram as tentativas ao gastar esta. Larga-se ao devolvê-la.
    spent: Option<Attempts>,
}

impl Ready {
    /// Só a pedido (`request`), e não de antemão. `authorized` são só os que podem **desbloquear**: nem os do UAC nem os da
    /// borda servem. Esgotadas as tentativas, é a oferta que o diz, assinada. Larga-se ao desbloquear.
    pub fn new(identity: &Identity, mut authorized: Vec<PublicKey>, attempts: Attempts, request: &[u8], now: Instant) -> Result<Self, Refused> {
        if request.len() != REQUEST_SIZE || request[..2] != [request::MARK, VERSION] {
            return Err(Refused::Malformed);
        }
        let left = attempts.left();
        let ephemeral = Ephemeral::new().ok_or(Refused::Closed)?;
        let mut message = vec![OFFER, VERSION, left];
        message.extend_from_slice(&identity.public());
        message.extend_from_slice(&ephemeral.public);
        let signature = identity.sign(OFFERED, &[request, &message]);
        message.extend_from_slice(&signature);
        authorized.truncate(MAX_CONTROLLERS);
        Ok(Self { message, left, ephemeral: (left > 0).then_some(ephemeral), authorized, made: now, bad: 0 })
    }

    /// O que se manda a quem controla.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Quem pediu, o PIN e por onde se responde. A tentativa conta logo: quem chama guarda `attempts` **antes** de escrever o PIN,
    /// e sem conseguir guardá-lo não o escreve.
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
        attempts.spend(self.left)?;
        let spent = Some(*attempts);
        let keys = ephemeral.agree(&public, KEYS, [&self.message, &ask[..ASK_HEAD]])?;
        let mut body = Wiped::<{ pin::SIZE + TAG }>::new();
        body.0.copy_from_slice(&ask[ASK_HEAD..ASK_BODY]);
        let open = keys.to_helper.open_in_place(nonce(), Aad::empty(), body.0.as_mut_slice()).map_err(|_| Refused::Signature)?;
        let pin = Pin::read(open).ok_or(Refused::Malformed)?;
        Ok((who, pin, Answer { key: keys.to_viewer, spent }))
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
    /// Devolve a tentativa, uma só vez, e **só se o PIN nunca começou a ser escrito**: a meio, ou na dúvida, fica gasta. Quem chama
    /// guarda `attempts` a seguir; sem conseguir, vale o que já estava guardado. Se entretanto mudaram, não se devolve nada.
    pub fn give_back(&mut self, attempts: &mut Attempts) -> bool {
        let same = self.spent.take() == Some(*attempts);
        if same {
            attempts.give_back();
        }
        same
    }

    pub fn say(self, outcome: Outcome) -> Result<Vec<u8>, Refused> {
        let mut body = vec![outcome.mark()];
        self.key.seal_in_place_append_tag(nonce(), Aad::empty(), &mut body).map_err(|_| Refused::Closed)?;
        Ok([&[REPLY, VERSION], &body[..]].concat())
    }
}
