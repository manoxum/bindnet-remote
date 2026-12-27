//! As provas e as chaves de uma ligação.
use anyhow::{Context, Result, ensure};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use super::super::pacts::{NEW, Pact};
use super::super::sealed;
use super::{Raw, Reader, Writer};

pub fn mac(key: &[u8; 32], label: &str, parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC aceita qualquer tamanho");
    mac.update(label.as_bytes());
    parts.iter().for_each(|part| mac.update(part));
    mac
}

/// Uma chave por ligação. O sistema dá a aleatoriedade; sem ela não há ligação.
pub fn ephemeral() -> Result<StaticSecret> {
    let mut bytes = Zeroizing::new([0; 32]);
    getrandom::fill(&mut *bytes).ok().context("o sistema não dá números aleatórios")?;
    Ok(StaticSecret::from(*bytes))
}

/// As duas chaves de uma ligação: a de quem ligou e a de quem atendeu.
pub fn expand(private: StaticSecret, public: [u8; 32], key: &[u8; 32], request: &[u8], response: &[u8]) -> Result<Zeroizing<[u8; 64]>> {
    let shared = private.diffie_hellman(&PublicKey::from(public));
    ensure!(shared.was_contributory(), "chave pública inválida");
    let transcript = Sha256::new().chain_update(request).chain_update(response).finalize();
    let label: &[u8] = if request[4] == NEW { b"bindnet-control-v2" } else { b"bindnet-control-v1" };
    let mut keys = Zeroizing::new([0; 64]);
    hkdf::Hkdf::<Sha256>::new(Some(key), shared.as_bytes()).expand_multi_info(&[label, &transcript], &mut *keys).ok().context("derivação da chave")?;
    Ok(keys)
}

/// `accepted`: foi o outro lado que ligou.
pub fn derive(
    raw: Raw,
    private: StaticSecret,
    public: [u8; 32],
    key: &[u8; 32],
    request: &[u8],
    response: &[u8],
    accepted: Option<Pact>,
) -> Result<(Reader, Writer)> {
    let keys = expand(private, public, key, request, response)?;
    let new = request[4] == NEW;
    let (first, second) = (keys[..32].try_into().unwrap(), keys[32..].try_into().unwrap());
    let (mine, theirs) = if accepted.is_none() { (first, second) } else { (second, first) };
    Ok(sealed::open(raw, mine, theirs, new, accepted.filter(|_| new)))
}
