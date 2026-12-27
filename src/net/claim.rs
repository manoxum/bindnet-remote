//! O meio declarado por quem ligou, assinado no pedido, contra o que se vê deste lado. Vale sempre o
//! que se vê; o que o outro diz só pode recusar a ligação ou baixá-la para rede.
use anyhow::{Result, bail};

use crate::link::Medium;
use crate::wire::conn::{BLUETOOTH, Claim, DIRECT, NETWORK, USB};
use crate::wire::pacts::OLD;

/// O meio com que se anuncia um canal deste tipo.
pub fn code(kind: &str) -> u8 {
    match kind {
        "usb" => USB,
        "bluetooth" => BLUETOOTH,
        "p2p" => DIRECT,
        _ => NETWORK,
    }
}

/// O meio que fica a valer, dos dois lados. Um pedido que diz vir por cabo e chega pela rede passou
/// por alguém no caminho: recusa-se. Um que diz vir pela rede nunca passa a valer como cabo.
pub fn settle(claim: Claim, seen: Medium) -> Result<Medium> {
    match (claim.medium, code(seen.kind)) {
        (declared, observed) if declared == observed => Ok(seen),
        // Antes da versão 2 os computadores diziam sempre «rede», mesmo por cabo.
        (NETWORK, USB) if claim.version == OLD => Ok(seen),
        (NETWORK, USB) => Ok(Medium { kind: "network", ..seen }),
        _ => bail!("o meio declarado não é aquele por onde a ligação chegou"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::pacts::NEW;

    fn settled(version: u8, medium: u8, kind: &'static str) -> Option<&'static str> {
        settle(Claim { version, medium }, Medium { kind, name: "x".into() }).ok().map(|medium| medium.kind)
    }

    #[test]
    fn a_declared_medium_never_gains_anything() {
        for version in [OLD, NEW] {
            assert_eq!(settled(version, USB, "network"), None, "diz cabo e chega pela rede");
            assert_eq!(settled(version, USB, "bluetooth"), None);
            assert_eq!(settled(version, NETWORK, "bluetooth"), None);
            assert_eq!(settled(version, BLUETOOTH, "network"), None);
            assert_eq!(settled(version, 9, "network"), None);
            assert_eq!(settled(version, USB, "usb"), Some("usb"));
            assert_eq!(settled(version, NETWORK, "network"), Some("network"));
            assert_eq!(settled(version, NETWORK, "gateway"), Some("gateway"));
        }
        assert_eq!(settled(NEW, NETWORK, "usb"), Some("network"), "os dois lados ficam com o mesmo");
        assert_eq!(settled(OLD, NETWORK, "usb"), Some("usb"), "um computador antigo por Thunderbolt");
    }
}
