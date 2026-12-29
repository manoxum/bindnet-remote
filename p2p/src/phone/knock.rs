//! A batida do telefone. Antes de emparelhar é uma pergunta como a dos computadores, a que o outro
//! só responde com o QR à mostra; depois leva a hora e a assinatura da chave do emparelhamento, e o
//! computador não responde a mais nada.
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;

const MAGIC: &[u8] = b"\x02bindnet1";
const ASK: u8 = 0;
const SIGNED: u8 = 3;
const NONCE: usize = 16;

pub fn packet(key: &[u8]) -> Result<Vec<u8>> {
    let mut mine = [0; NONCE];
    getrandom::fill(&mut mine).ok().context("o sistema não dá números aleatórios")?;
    if key.is_empty() {
        return Ok([MAGIC, &[ASK], &mine, &[0; NONCE]].concat());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    mine[..8].copy_from_slice(&now.to_be_bytes());
    Ok([MAGIC, &[SIGNED], &mine, &tag(key, &mine)].concat())
}

pub fn tag(key: &[u8], mine: &[u8; NONCE]) -> [u8; NONCE] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC aceita qualquer tamanho");
    for part in [MAGIC, &[SIGNED], mine] {
        mac.update(part);
    }
    let sum = mac.finalize().into_bytes();
    std::array::from_fn(|at| sum[at])
}
