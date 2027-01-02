//! O lado de quem controla: o PIN só se cifra para o ajudante cuja identidade se fixou ao ligar.
use std::time::Instant;

use ring::aead::{Aad, LessSafeKey};

use super::{ASK, ASKED, KEYS, LIMIT, OFFER, OFFER_BODY, OFFER_SIZE, OFFERED, Pin, REPLY, REPLY_LIFE, REPLY_SIZE, VERSION, nonce, part};
use crate::Refused;
use crate::identity::{Identity, PublicKey, verify};
use crate::view::keys::Ephemeral;

/// À espera do resultado de um PIN.
pub struct Waiting {
    key: LessSafeKey,
    left: u8,
    sent: Instant,
}

/// O pedido a enviar. `pinned` é a identidade do ajudante guardada ao ligar. Gasta o PIN: outra tentativa escreve-se de novo.
pub fn ask(identity: &Identity, pinned: &PublicKey, offer: &[u8], pin: Pin, now: Instant) -> Result<(Vec<u8>, Waiting), Refused> {
    if offer.len() != OFFER_SIZE || offer[..2] != [OFFER, VERSION] || !(1..=LIMIT).contains(&offer[2]) {
        return Err(Refused::Malformed);
    }
    let (body, signature) = offer.split_at(OFFER_BODY);
    if part(body, 3) != Some(*pinned) {
        return Err(Refused::Identity);
    }
    if !verify(pinned, OFFERED, &[body], signature) {
        return Err(Refused::Signature);
    }
    let ephemeral = Ephemeral::new().ok_or(Refused::Closed)?;
    let mut message = vec![ASK, VERSION];
    message.extend_from_slice(&identity.public());
    message.extend_from_slice(&ephemeral.public);
    let keys = ephemeral.agree(&part(body, 35).ok_or(Refused::Malformed)?, KEYS, [offer, &message])?;
    // Cifra-se onde está: não fica outra cópia por apagar.
    let Pin(mut pin) = pin;
    let tag = keys.to_helper.seal_in_place_separate_tag(nonce(), Aad::empty(), pin.0.as_mut_slice()).map_err(|_| Refused::Closed)?;
    message.extend_from_slice(pin.0.as_slice());
    message.extend_from_slice(tag.as_ref());
    let signature = identity.sign(ASKED, &[offer, &message]);
    message.extend_from_slice(&signature);
    Ok((message, Waiting { key: keys.to_viewer, left: LIMIT - offer[2], sent: now }))
}

impl Waiting {
    /// As tentativas que sobram se esta falhar.
    pub fn left(&self) -> u8 {
        self.left
    }

    /// Se desbloqueou. Uma recusa quer dizer que não se sabe, e não que o PIN estava errado.
    pub fn read(self, reply: &[u8], now: Instant) -> Result<bool, Refused> {
        if now.duration_since(self.sent) >= REPLY_LIFE {
            return Err(Refused::Expired);
        }
        if reply.len() != REPLY_SIZE || reply[..2] != [REPLY, VERSION] {
            return Err(Refused::Malformed);
        }
        let mut body = reply[2..].to_vec();
        match self.key.open_in_place(nonce(), Aad::empty(), &mut body).map_err(|_| Refused::Signature)? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(Refused::Malformed),
        }
    }
}
