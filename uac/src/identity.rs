//! Chaves de longa duração (ed25519) do controlador e do ajudante.
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};

pub type PublicKey = [u8; 32];

pub struct Identity(Ed25519KeyPair);

impl Identity {
    /// Uma chave nova e os bytes a guardar (PKCS#8), que são o segredo.
    pub fn generate() -> Option<(Self, Vec<u8>)> {
        let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).ok()?;
        let bytes = secret.as_ref().to_vec();
        Some((Self::load(&bytes)?, bytes))
    }

    pub fn load(secret: &[u8]) -> Option<Self> {
        Ed25519KeyPair::from_pkcs8(secret).ok().map(Self)
    }

    pub fn public(&self) -> PublicKey {
        let mut key = [0; 32];
        key.copy_from_slice(self.0.public_key().as_ref());
        key
    }

    /// `domain` separa os usos: a assinatura de uma mensagem não serve noutra.
    pub(crate) fn sign(&self, domain: &str, parts: &[&[u8]]) -> [u8; 64] {
        let mut signature = [0; 64];
        signature.copy_from_slice(self.0.sign(&joined(domain, parts)).as_ref());
        signature
    }
}

pub(crate) fn verify(key: &PublicKey, domain: &str, parts: &[&[u8]], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ED25519, key).verify(&joined(domain, parts), signature).is_ok()
}

fn joined(domain: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut all = b"bindnet-uac 1\0".to_vec();
    all.extend_from_slice(domain.as_bytes());
    all.push(0);
    for part in parts {
        all.extend_from_slice(part);
    }
    all
}

/// O que as duas pessoas comparam na inscrição: o SHA-256 da chave, em grupos de quatro.
pub fn fingerprint(key: &PublicKey) -> String {
    let hex: String = digest(&SHA256, key).as_ref().iter().map(|byte| format!("{byte:02X}")).collect();
    hex.as_bytes().chunks(4).map(|group| String::from_utf8_lossy(group).into_owned()).collect::<Vec<_>>().join(" ")
}

/// A chave pública como se escreve à mão: 64 algarismos hexadecimais.
pub fn parse_key(text: &str) -> Option<PublicKey> {
    let text = text.as_bytes();
    if text.len() != 64 || !text.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut key = [0; 32];
    for (byte, pair) in key.iter_mut().zip(text.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}
