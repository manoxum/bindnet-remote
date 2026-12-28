use crate::quic::keys::{Fingerprint, fingerprint};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

/// Tamanho de uma chave pública Ed25519 com o cabeçalho que diz o que ela é.
const KEY: usize = 44;

/// Onde este lado espera por UDP e a chave que vai mostrar. Só segue pelo canal autenticado.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub port: u16,
    key: String,
}

impl Offer {
    pub fn new(port: u16, key: &[u8]) -> Offer {
        Offer { port, key: key.iter().map(|byte| format!("{byte:02x}")).collect() }
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn read(data: &[u8]) -> Result<(u16, Fingerprint)> {
        let offer: Offer = serde_json::from_slice(data)?;
        ensure!(offer.port >= 1024 && offer.key.len() == 2 * KEY && offer.key.is_ascii(), "oferta de UDP inválida");
        let key = (0..KEY).map(|at| u8::from_str_radix(&offer.key[2 * at..2 * at + 2], 16)).collect::<Result<Vec<u8>, _>>();
        Ok((offer.port, fingerprint(&key.context("oferta de UDP inválida")?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_offer_is_read() {
        let good = Offer::new(40_000, &[7; KEY]);
        assert_eq!(Offer::read(&good.encode()).unwrap(), (40_000, fingerprint(&[7; KEY])));
        for (port, key) in [(80, "07".repeat(KEY)), (40_000, "07".repeat(KEY - 1)), (40_000, "zz".repeat(KEY)), (40_000, "é".repeat(KEY))] {
            assert!(Offer::read(&Offer { port, key }.encode()).is_err());
        }
        assert!(Offer::read(b"{\"port\":70000,\"key\":\"\"}").is_err() && Offer::read(b"").is_err());
    }
}
