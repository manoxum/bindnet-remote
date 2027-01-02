//! O que o Windows sabe de uma placa de rede.
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};

/// Se há um aparelho por trás, e a descrição do fabricante.
pub fn card(index: u32) -> Option<(bool, String)> {
    // SAFETY: a estrutura é nossa; só se preenche se o índice existir.
    unsafe {
        let mut row: MIB_IF_ROW2 = std::mem::zeroed();
        row.InterfaceIndex = index;
        if GetIfEntry2(&mut row) != 0 {
            return None;
        }
        let end = row.Description.iter().position(|unit| *unit == 0).unwrap_or(row.Description.len());
        // O primeiro sinal é o de haver aparelho.
        Some((row.InterfaceAndOperStatusFlags._bitfield & 1 != 0, String::from_utf16_lossy(&row.Description[..end])))
    }
}

#[cfg(test)]
mod tests {
    use super::card;

    /// As placas verdadeiras de quem corre os testes: cada uma tem uma descrição, e o próprio computador não é aparelho.
    #[test]
    fn every_card_here_is_described() {
        for one in if_addrs::get_if_addrs().unwrap() {
            let (real, about) = card(one.index.unwrap()).unwrap();
            println!("{real} {about}");
            assert!(!about.is_empty());
            assert!(!real || !one.ip().is_loopback());
        }
        assert!(card(u32::MAX).is_none());
    }
}
