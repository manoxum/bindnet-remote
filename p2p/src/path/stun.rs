//! Pergunta a um servidor STUN com que endereço este socket é visto de fora (RFC 8489): só o
//! pedido BINDING e o endereço que vem na resposta.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use anyhow::{Context, Result};

const REQUEST: u16 = 0x0001;
const ANSWER: u16 = 0x0101;
const COOKIE: u32 = 0x2112_A442;
const HEAD: usize = 20;
const XOR_MAPPED: u16 = 0x0020;

/// Uma pergunta; só a resposta com o mesmo número vale.
pub struct Query {
    id: [u8; 12],
}

impl Query {
    pub fn new() -> Result<Query> {
        let mut id = [0; 12];
        getrandom::fill(&mut id).ok().context("o sistema não dá números aleatórios")?;
        Ok(Query { id })
    }

    pub fn packet(&self) -> Vec<u8> {
        [&REQUEST.to_be_bytes()[..], &[0, 0], &COOKIE.to_be_bytes(), &self.id].concat()
    }

    /// O endereço visto de fora, se for mesmo a resposta a esta pergunta.
    pub fn read(&self, packet: &[u8]) -> Option<SocketAddr> {
        let (head, mut rest) = packet.split_at_checked(HEAD)?;
        let size = short(head, 2)? as usize;
        if short(head, 0)? != ANSWER || size != rest.len() || head[4..8] != COOKIE.to_be_bytes() || head[8..] != self.id {
            return None;
        }
        while !rest.is_empty() {
            let (kind, size) = (short(rest, 0)?, short(rest, 2)? as usize);
            let value = rest.get(4..4 + size)?;
            if kind == XOR_MAPPED {
                return self.unmask(value);
            }
            // Cada campo ocupa um múltiplo de quatro; o enchimento do último pode faltar.
            rest = rest.get(4 + size.next_multiple_of(4)..).unwrap_or_default();
        }
        None
    }

    fn unmask(&self, value: &[u8]) -> Option<SocketAddr> {
        let port = short(value, 2)? ^ (COOKIE >> 16) as u16;
        let mask = [&COOKIE.to_be_bytes()[..], &self.id].concat();
        let plain = |at: usize| value[4 + at] ^ mask[at];
        let ip: IpAddr = match (value[1], value.len()) {
            (1, 8) => Ipv4Addr::from(std::array::from_fn::<u8, 4, _>(plain)).into(),
            (2, 20) => Ipv6Addr::from(std::array::from_fn::<u8, 16, _>(plain)).into(),
            _ => return None,
        };
        Some(SocketAddr::new(ip, port))
    }
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
    }

    /// Os exemplos da RFC 5769 (2.2 e 2.3).
    #[test]
    fn reads_the_answers_of_the_standard() {
        let query = Query { id: hex("b7e7a701bc34d686fa87dfae").try_into().unwrap() };
        let v4 = "0101003c2112a442b7e7a701bc34d686fa87dfae8022000b7465737420766563746f7220002000080001a147e112a643\
                  000800142b91f599fd9e90c38c7489f92af9ba53f06be7d780280004c07d4c96";
        assert_eq!(query.read(&hex(v4)), Some("192.0.2.1:32853".parse().unwrap()));
        let v6 = "010100482112a442b7e7a701bc34d686fa87dfae8022000b7465737420766563746f7220002000140002a1470113a9fa\
                  a5d3f179bc25f4b5bed2b9d900080014a382954e4be67bf11784c97c8292c275bfe3ed4180280004c8fb0b4c";
        assert_eq!(query.read(&hex(v6)), Some("[2001:db8:1234:5678:11:2233:4455:6677]:32853".parse().unwrap()));
        // Cortada, com outro número ou de outro tipo, não vale nem rebenta.
        let good = hex(v4);
        for cut in 0..good.len() {
            assert_eq!(query.read(&good[..cut]), None, "{cut}");
        }
        assert_eq!(Query { id: [0; 12] }.read(&good), None);
        assert_eq!(query.read(&query.packet()), None);
        for at in 0..good.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = value;
                let _ = query.read(&bad);
            }
        }
    }
}
