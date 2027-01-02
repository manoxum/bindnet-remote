//! O lado de quem controla: só responde ao ajudante cuja identidade fixou ao ligar.
use std::time::Instant;

use super::channel::Role;
use super::keys::Ephemeral;
use super::offer::{ANSWERED, OFFERED, session};
use super::{ANSWER, Channel, Hello, KEYS, OFFER};
use crate::Refused;
use crate::identity::{Identity, PublicKey, verify};

/// A resposta a enviar e a conversa. `pinned` é a identidade do ajudante guardada ao ligar e `challenge` o
/// desafio do mesmo UAC. Enquanto nada se decifrar, não se mostra nada como confirmado: uma oferta antiga,
/// repetida, passa aqui mas não dá imagem.
pub fn view(identity: &Identity, pinned: &PublicKey, challenge: &[u8], offer: &[u8], now: Instant) -> Result<(Vec<u8>, Channel), Refused> {
    let (hello, body, signature) = Hello::read(offer, OFFER)?;
    if hello.identity != *pinned {
        return Err(Refused::Identity);
    }
    if !verify(pinned, OFFERED, &[body], signature) {
        return Err(Refused::Signature);
    }
    if hello.session != session(challenge)? {
        return Err(Refused::Session);
    }
    let ephemeral = Ephemeral::new().ok_or(Refused::Closed)?;
    let mut answer = Hello { session: hello.session, identity: identity.public(), ephemeral: ephemeral.public }.write(ANSWER);
    let signed = identity.sign(ANSWERED, &[offer, &answer]);
    answer.extend_from_slice(&signed);
    let keys = ephemeral.agree(&hello.ephemeral, KEYS, [offer, &answer])?;
    Ok((answer, Channel::new(Role::Viewer, keys.to_helper, keys.to_viewer, now, now)))
}
