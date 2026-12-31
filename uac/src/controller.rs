//! O lado de quem controla: assina os gestos para a sessão que o outro computador mostrou. Uma
//! chave por computador controlado, para um gesto feito para um não servir noutro.
use crate::identity::Identity;
use crate::{CHALLENGE, CHALLENGE_SIZE, GESTURE, Gesture, Refused};

pub struct Signer {
    identity: Identity,
    session: [u8; 16],
    sent: u64,
}

impl Signer {
    pub fn answer(identity: Identity, challenge: &[u8]) -> Result<Self, Refused> {
        if challenge.len() != CHALLENGE_SIZE || challenge[0] != CHALLENGE {
            return Err(Refused::Malformed);
        }
        let session = challenge[1..].try_into().map_err(|_| Refused::Malformed)?;
        Ok(Self { identity, session, sent: 0 })
    }

    pub fn sign(&mut self, gesture: Gesture) -> Vec<u8> {
        self.sent += 1;
        let mut message = vec![GESTURE];
        message.extend_from_slice(&self.session);
        message.extend_from_slice(&self.sent.to_be_bytes());
        message.extend_from_slice(&gesture.encode());
        let signature = self.identity.sign("gesture", &[&message]);
        message.extend_from_slice(&signature);
        message
    }
}
