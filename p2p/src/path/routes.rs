//! ROUTES: por onde se chega a um lado e o que ele vai mostrar no aperto de mão.
use std::net::{IpAddr, SocketAddr};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::quic::keys::Fingerprint;

const MAX_BYTES: usize = 4 << 10;
pub const MAX_ADDRESSES: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct Routes {
    pub round: u32,
    pub addresses: Vec<SocketAddr>,
    pub certificate: Fingerprint,
    /// Sabe levar gestos, som e imagem em ligações à parte.
    pub flows: bool,
}

#[derive(Serialize, Deserialize)]
struct Text {
    round: u32,
    addresses: Vec<String>,
    certificate: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    flows: bool,
}

impl Routes {
    pub fn encode(&self) -> Vec<u8> {
        let text = Text {
            round: self.round,
            addresses: self.addresses.iter().map(SocketAddr::to_string).collect(),
            certificate: self.certificate.iter().map(|byte| format!("{byte:02x}")).collect(),
            flows: self.flows,
        };
        serde_json::to_vec(&text).unwrap_or_default()
    }

    /// Ou vale tudo, ou nada.
    pub fn read(data: &[u8]) -> Result<Routes> {
        ensure!(data.len() <= MAX_BYTES, "ROUTES demasiado grande");
        let text: Text = serde_json::from_slice(data).context("ROUTES inválido")?;
        ensure!((1..=MAX_ADDRESSES).contains(&text.addresses.len()), "ROUTES sem endereços ou com endereços a mais");
        let addresses = text.addresses.iter().map(|address| address.parse().ok().filter(usable)).collect::<Option<Vec<_>>>();
        let hex = &text.certificate;
        ensure!(hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()), "certificado inválido em ROUTES");
        let mut certificate = [0; 32];
        for (at, byte) in certificate.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * at..2 * at + 2], 16)?;
        }
        Ok(Routes { round: text.round, addresses: addresses.context("endereço inválido em ROUTES")?, certificate, flows: text.flows })
    }
}

/// Um endereço a que faz sentido bater à porta: de um só aparelho, e nunca este.
pub fn usable(address: &SocketAddr) -> bool {
    let ip = match address.ip() {
        IpAddr::V4(v4) => !(v4.is_loopback() || v4.is_multicast() || v4.is_broadcast() || v4.is_link_local()) && (1..240).contains(&v4.octets()[0]),
        IpAddr::V6(v6) => {
            let odd = v6.is_loopback() || v6.is_multicast() || v6.is_unspecified() || v6.is_unicast_link_local();
            !odd && v6.to_ipv4().is_none() && !matches!(address, SocketAddr::V6(v6) if v6.scope_id() != 0)
        }
    };
    ip && address.port() != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(addresses: &[&str], certificate: &str) -> Vec<u8> {
        serde_json::json!({ "round": 3, "addresses": addresses, "certificate": certificate }).to_string().into_bytes()
    }

    #[test]
    fn only_a_whole_and_sane_message_is_read() {
        let hash = "0a".repeat(32);
        let good =
            Routes { round: 3, addresses: vec!["192.0.2.7:4000".parse().unwrap(), "[2001:db8::1]:9".parse().unwrap()], certificate: [10; 32], flows: false };
        assert_eq!(Routes::read(&good.encode()).unwrap(), good);
        assert_eq!(Routes::read(&text(&["192.0.2.7:4000", "[2001:db8::1]:9"], &hash)).unwrap(), good);
        assert!(!String::from_utf8(good.encode()).unwrap().contains("flows"));
        for address in [
            "127.0.0.1:9",
            "0.0.0.0:9",
            "0.1.2.3:9",
            "224.0.0.1:9",
            "255.255.255.255:9",
            "240.0.0.1:9",
            "169.254.1.1:9",
            "192.0.2.7:0",
            "192.0.2.7",
            "nome:80",
            "192.0.2.7:70000",
            "[::1]:9",
            "[::]:9",
            "[ff02::1]:9",
            "[fe80::1]:9",
            "[fe80::1%2]:9",
            "[::ffff:127.0.0.1]:9",
            "[2001:db8::1%1]:9",
            "",
        ] {
            assert!(Routes::read(&text(&["192.0.2.7:4000", address], &hash)).is_err(), "{address}");
        }
        for (addresses, hash) in [(0, &*hash), (17, &hash), (1, "0a"), (1, &"zz".repeat(32)), (1, &"é".repeat(32))] {
            assert!(Routes::read(&text(&vec!["192.0.2.7:4000"; addresses], hash)).is_err());
        }
        let whole = good.encode();
        assert!((0..whole.len()).all(|cut| Routes::read(&whole[..cut]).is_err()));
        assert!(Routes::read(&[b' '; MAX_BYTES + 1]).is_err() && Routes::read("[".repeat(4000).as_bytes()).is_err());
        assert!(Routes::read(br#"{"round":-1,"addresses":["192.0.2.7:4000"],"certificate":""}"#).is_err());
    }
}
