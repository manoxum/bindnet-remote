//! Aperto de mão com chave partilhada e X25519 efémero; depois seguem molduras cifradas (ver sealed.rs).
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;
use x25519_dalek::{PublicKey, StaticSecret};

use super::sealed;
pub use super::sealed::{Reader, Writer};

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}
pub type Raw = Box<dyn Stream>;

/// Meios anunciados no pedido.
pub const NETWORK: u8 = 1;
#[cfg(target_os = "linux")]
pub const BLUETOOTH: u8 = 2;

/// Internet direta (ver direct/).
pub const DIRECT: u8 = 4;

const MAGIC: &[u8] = b"BNRC";
const VERSION: u8 = 1;
const SIGNED: usize = 4 + 3 + 16 + 32;
const REQUEST: usize = SIGNED + 32;
const PATIENCE: Duration = Duration::from_secs(8);

/// O que os dois lados sabem de um acordo de controle.
#[derive(Clone)]
pub struct Secret {
    pub id: [u8; 16],
    pub key: [u8; 32],
    /// Este lado emitiu o emparelhamento.
    pub issuer: bool,
}

fn mac(key: &[u8; 32], label: &str, parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC aceita qualquer tamanho");
    mac.update(label.as_bytes());
    parts.iter().for_each(|part| mac.update(part));
    mac
}

/// Uma chave por ligação. O sistema dá a aleatoriedade; sem ela não há ligação.
fn ephemeral() -> Result<StaticSecret> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok().context("o sistema não dá números aleatórios")?;
    Ok(StaticSecret::from(bytes))
}

pub async fn dial(raw: Raw, medium: u8, secret: &Secret) -> Result<(Reader, Writer)> {
    timeout(PATIENCE, dial_now(raw, medium, secret)).await.context("o outro nó não respondeu ao aperto de mão")?
}

async fn dial_now(mut raw: Raw, medium: u8, secret: &Secret) -> Result<(Reader, Writer)> {
    let private = ephemeral()?;
    let mut request = [MAGIC, &[VERSION, medium, secret.issuer as u8], &secret.id, PublicKey::from(&private).as_bytes()].concat();
    let proof = mac(&secret.key, "client", &[&request]).finalize().into_bytes();
    request.extend(proof);
    raw.write_all(&request).await?;
    raw.flush().await?;
    let mut response = [0; 64];
    raw.read_exact(&mut response).await.context("o outro nó recusou a ligação")?;
    let public: [u8; 32] = response[..32].try_into().unwrap();
    mac(&secret.key, "server", &[&request, &public]).verify_slice(&response[32..]).ok().context("o outro lado não provou ter a chave deste acordo")?;
    derive(raw, private, public, &secret.key, &request, &response, true)
}

/// Atende um pedido; `find` devolve o acordo desse emparelhamento.
pub async fn accept(raw: Raw, find: impl Fn(&[u8; 16]) -> Option<Secret>) -> Result<(Reader, Writer, [u8; 16], u8)> {
    timeout(PATIENCE, accept_now(raw, find)).await.context("pedido incompleto")?
}

async fn accept_now(mut raw: Raw, find: impl Fn(&[u8; 16]) -> Option<Secret>) -> Result<(Reader, Writer, [u8; 16], u8)> {
    let mut request = [0; REQUEST];
    raw.read_exact(&mut request).await?;
    ensure!(&request[..4] == MAGIC && request[4] == VERSION, "protocolo de controle desconhecido");
    let id: [u8; 16] = request[7..23].try_into().unwrap();
    let Some(secret) = find(&id) else { bail!("pedido sem acordo de controle válido") };
    mac(&secret.key, "client", &[&request[..SIGNED]]).verify_slice(&request[SIGNED..]).ok().context("pedido sem acordo de controle válido")?;
    ensure!(request[6] != secret.issuer as u8, "pedido refletido");
    let public: [u8; 32] = request[23..SIGNED].try_into().unwrap();
    let private = ephemeral()?;
    let mut response = PublicKey::from(&private).as_bytes().to_vec();
    let proof = mac(&secret.key, "server", &[&request, &response]).finalize().into_bytes();
    response.extend(proof);
    raw.write_all(&response).await?;
    raw.flush().await?;
    let (reader, writer) = derive(raw, private, public, &secret.key, &request, &response, false)?;
    Ok((reader, writer, id, request[5]))
}

fn derive(raw: Raw, private: StaticSecret, public: [u8; 32], key: &[u8; 32], request: &[u8], response: &[u8], dialed: bool) -> Result<(Reader, Writer)> {
    let shared = private.diffie_hellman(&PublicKey::from(public));
    ensure!(shared.was_contributory(), "chave pública inválida");
    let transcript = Sha256::new().chain_update(request).chain_update(response).finalize();
    let mut keys = [0; 64];
    hkdf::Hkdf::<Sha256>::new(Some(key), shared.as_bytes())
        .expand_multi_info(&[b"bindnet-control-v1", &transcript], &mut keys)
        .ok()
        .context("derivação da chave")?;
    let (first, second) = (keys[..32].try_into().unwrap(), keys[32..].try_into().unwrap());
    let (mine, theirs) = if dialed { (first, second) } else { (second, first) };
    Ok(sealed::open(raw, mine, theirs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(issuer: bool, fill: u8) -> Secret {
        Secret { id: [7; 16], key: [fill; 32], issuer }
    }

    async fn connect(client: Secret, server: Secret) -> (Result<(Reader, Writer)>, Result<(Reader, Writer, [u8; 16], u8)>) {
        let (a, b) = tokio::io::duplex(1 << 20);
        tokio::join!(dial(Box::new(a), NETWORK, &client), accept(Box::new(b), |id| (*id == server.id).then(|| server.clone())))
    }

    #[tokio::test]
    async fn frames_travel_both_ways() {
        let (a, b) = connect(secret(true, 1), secret(false, 1)).await;
        let ((mut ar, mut aw), (mut br, mut bw, id, medium)) = (a.unwrap(), b.unwrap());
        assert_eq!((id, medium), ([7; 16], NETWORK));
        for size in [0, 8, 70_000] {
            aw.write(5, &vec![7; size]).await.unwrap();
            assert_eq!(br.read().await.unwrap(), (5, vec![7; size]));
            bw.write(6, &vec![8; size]).await.unwrap();
            assert_eq!(ar.read().await.unwrap(), (6, vec![8; size]));
        }
    }

    #[tokio::test]
    async fn refuses_wrong_key_and_reflection() {
        for (client, server) in [(secret(true, 1), secret(false, 2)), (secret(true, 1), secret(true, 1))] {
            let (a, b) = connect(client, server).await;
            assert!(a.is_err() && b.is_err());
        }
    }
}
