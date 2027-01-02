//! As chaves de uma sessão: X25519 dos dois lados, HKDF-SHA256 e uma chave por sentido. Dependem de tudo o
//! que os dois disseram, com as assinaturas.
use ring::aead::{CHACHA20_POLY1305, LessSafeKey, UnboundKey};
use ring::agreement::{EphemeralPrivateKey, UnparsedPublicKey, X25519, agree_ephemeral};
use ring::digest::{Context, SHA256};
use ring::hkdf::{HKDF_SHA256, Salt};
use ring::rand::SystemRandom;

use crate::Refused;

pub(crate) struct Ephemeral {
    secret: EphemeralPrivateKey,
    pub public: [u8; 32],
}

pub(crate) struct Pair {
    pub to_viewer: LessSafeKey,
    pub to_helper: LessSafeKey,
}

impl Ephemeral {
    pub fn new() -> Option<Self> {
        let secret = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).ok()?;
        let public = secret.compute_public_key().ok()?.as_ref().try_into().ok()?;
        Some(Self { secret, public })
    }

    /// Gasta a chave. `label` separa os usos: as de ver um UAC não servem no PIN. O `ring` recusa uma chave do outro lado que dê um segredo nulo.
    pub fn agree(self, peer: &[u8; 32], label: &[u8], [offer, answer]: [&[u8]; 2]) -> Result<Pair, Refused> {
        // Os dois têm tamanho fixo: juntos não há duas leituras.
        let mut said = Context::new(&SHA256);
        said.update(offer);
        said.update(answer);
        let salt = Salt::new(HKDF_SHA256, said.finish().as_ref());
        agree_ephemeral(self.secret, &UnparsedPublicKey::new(&X25519, peer), |shared| {
            let root = salt.extract(shared);
            let key = |way: &[u8]| {
                let parts = [label, way];
                root.expand(&parts, &CHACHA20_POLY1305).map(|bytes| LessSafeKey::new(UnboundKey::from(bytes)))
            };
            Some(Pair { to_viewer: key(b"to viewer").ok()?, to_helper: key(b"to helper").ok()? })
        })
        .ok()
        .flatten()
        .ok_or(Refused::Malformed)
    }
}
