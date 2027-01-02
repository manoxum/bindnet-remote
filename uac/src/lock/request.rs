//! O que quem controla manda para ter uma oferta: um número ao acaso, que a assinatura cobre. Sem ele o agente respondia com
//! uma oferta antiga, e dizia «confirmado» ou «não há mais» quando já não era verdade.
use std::time::Instant;

use ring::rand::{SecureRandom, SystemRandom};

use super::{LIMIT, OFFER, OFFER_BODY, OFFER_LIFE, OFFER_SIZE, OFFERED, VERSION, part};
use crate::Refused;
use crate::identity::{PublicKey, verify};

pub(super) const MARK: u8 = 11;
pub const REQUEST_SIZE: usize = 2 + 16;

/// Um por oferta, e curto como ela: o agente não entrega mais tarde uma que guardou.
pub struct Request {
    message: [u8; REQUEST_SIZE],
    born: Instant,
}

impl Request {
    pub fn new(now: Instant) -> Option<Self> {
        let mut all = [MARK, VERSION].repeat(REQUEST_SIZE / 2);
        SystemRandom::new().fill(&mut all[2..]).ok()?;
        Some(Self { message: all.try_into().ok()?, born: now })
    }

    /// O que se manda ao ajudante.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Confere que a oferta é do ajudante fixado ao ligar, e feita agora, antes de a pessoa escrever. Diz quantas tentativas
    /// restam; 0 é não haver mais, até alguém o permitir à frente do computador.
    pub fn left(&self, pinned: &PublicKey, offer: &[u8], now: Instant) -> Result<u8, Refused> {
        if now.duration_since(self.born) >= OFFER_LIFE {
            return Err(Refused::Expired);
        }
        if offer.len() != OFFER_SIZE || offer[..2] != [OFFER, VERSION] || offer[2] > LIMIT {
            return Err(Refused::Malformed);
        }
        let (body, signature) = offer.split_at(OFFER_BODY);
        if part(body, 3) != Some(*pinned) {
            return Err(Refused::Identity);
        }
        if !verify(pinned, OFFERED, &[&self.message, body], signature) {
            return Err(Refused::Signature);
        }
        Ok(offer[2])
    }
}
