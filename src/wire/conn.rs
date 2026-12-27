//! Aperto de mão com chave partilhada e X25519 efémero; depois seguem molduras cifradas (ver sealed.rs).
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use hmac::Mac;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;
use x25519_dalek::PublicKey;

use super::pacts::{NEW, OLD, Pact};
pub use super::sealed::{Reader, Writer};
use keys::{derive, ephemeral, mac};

mod keys;

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}
pub type Raw = Box<dyn Stream>;

/// Meios anunciados no pedido. Vão assinados e entram nas chaves: um pedido feito num meio não
/// serve noutro.
pub const NETWORK: u8 = 1;
pub const BLUETOOTH: u8 = 2;
pub const USB: u8 = 3;

/// Internet direta (ver direct/).
pub const DIRECT: u8 = 4;

const MAGIC: &[u8] = b"BNRC";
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

/// O que quem ligou diz de si, assinado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    pub version: u8,
    pub medium: u8,
}

/// Quem ligou foi recusado sem explicação: outra versão, outro meio, ou o acordo acabou.
#[derive(Debug)]
pub struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("o outro nó recusou a ligação")
    }
}

impl std::error::Error for Refused {}

/// Liga com a versão mais nova que o outro lado disse saber.
pub async fn dial(raw: Raw, medium: u8, secret: &Secret) -> Result<(Reader, Writer)> {
    timeout(PATIENCE, dial_now(raw, medium, secret)).await.context("o outro nó não respondeu ao aperto de mão")?
}

async fn dial_now(mut raw: Raw, medium: u8, secret: &Secret) -> Result<(Reader, Writer)> {
    let (private, pact) = (ephemeral()?, Pact::of(secret));
    let version = pact.version();
    let mut request = [MAGIC, &[version, medium, secret.issuer as u8], &secret.id, PublicKey::from(&private).as_bytes()].concat();
    let proof = mac(&secret.key, "client", &[&request]).finalize().into_bytes();
    request.extend(proof);
    raw.write_all(&request).await?;
    raw.flush().await?;
    let mut response = [0; 64];
    if raw.read_exact(&mut response).await.is_err() {
        // Por cabo, a recusa pode ser só do meio: quem chama repete como rede, com a mesma versão.
        if medium != USB || version == OLD {
            pact.refused(version);
        }
        return Err(Refused.into());
    }
    let public: [u8; 32] = response[..32].try_into().unwrap();
    // A resposta prova que o outro lado leu esta versão e este meio, tal como saíram daqui.
    mac(&secret.key, "server", &[&request, &public]).verify_slice(&response[32..]).ok().context("o outro lado não provou ter a chave deste acordo")?;
    if version == NEW {
        pact.settle();
    }
    derive(raw, private, public, &secret.key, &request, &response, None)
}

/// Atende um pedido; `find` devolve o acordo desse emparelhamento. Quem ligou só provou ter pedido
/// uma ligação alguma vez: o canal só se entrega depois de `confirmed`.
pub async fn accept(raw: Raw, find: impl Fn(&[u8; 16]) -> Option<Secret>) -> Result<(Reader, Writer, [u8; 16], Claim)> {
    accept_if(raw, find, Ok).await
}

/// O mesmo, se `fits` aceitar o que ele declarou. Decide-se antes de responder: assim quem ligou sabe
/// que foi recusado e pode voltar a pedir por outro meio.
pub async fn accept_if<T>(
    raw: Raw,
    find: impl Fn(&[u8; 16]) -> Option<Secret>,
    fits: impl FnOnce(Claim) -> Result<T>,
) -> Result<(Reader, Writer, [u8; 16], T)> {
    timeout(PATIENCE, accept_now(raw, find, fits)).await.context("pedido incompleto")?
}

async fn accept_now<T>(
    mut raw: Raw,
    find: impl Fn(&[u8; 16]) -> Option<Secret>,
    fits: impl FnOnce(Claim) -> Result<T>,
) -> Result<(Reader, Writer, [u8; 16], T)> {
    let mut request = [0; REQUEST];
    raw.read_exact(&mut request).await?;
    let claim = Claim { version: request[4], medium: request[5] };
    ensure!(&request[..4] == MAGIC && (OLD..=NEW).contains(&claim.version), "protocolo de controle desconhecido");
    let id: [u8; 16] = request[7..23].try_into().unwrap();
    let Some(secret) = find(&id) else { bail!("pedido sem acordo de controle válido") };
    mac(&secret.key, "client", &[&request[..SIGNED]]).verify_slice(&request[SIGNED..]).ok().context("pedido sem acordo de controle válido")?;
    ensure!(request[6] != secret.issuer as u8, "pedido refletido");
    let pact = Pact::of(&secret);
    ensure!(claim.version == NEW || !pact.refuses_old(), "este nó já falou a versão 2 do aperto de mão: a 1 já não serve");
    if claim.version == NEW {
        pact.heard(NEW);
    }
    let fitting = fits(claim)?;
    let public: [u8; 32] = request[23..SIGNED].try_into().unwrap();
    let private = ephemeral()?;
    let mut response = PublicKey::from(&private).as_bytes().to_vec();
    let proof = mac(&secret.key, "server", &[&request, &response]).finalize().into_bytes();
    response.extend(proof);
    raw.write_all(&response).await?;
    raw.flush().await?;
    let (reader, writer) = derive(raw, private, public, &secret.key, &request, &response, Some(pact))?;
    Ok((reader, writer, id, fitting))
}

/// O canal com quem ligou, já com a primeira moldura dele conferida. Não soma uma ida e volta: é a
/// apresentação, que ele envia logo a seguir à resposta.
pub async fn confirmed(mut reader: Reader) -> Result<Reader> {
    timeout(PATIENCE, reader.confirm()).await.context("quem ligou não provou ter as chaves")??;
    Ok(reader)
}

#[cfg(test)]
mod tests;
