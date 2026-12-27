//! As placas de rede de um Mac. Os nomes (`en0`, `en5`) não dizem o que são: sabe-o o sistema.
use crate::link::Medium;

/// Túneis, máquinas virtuais, AirDrop e partilha de internet: nunca levam a outro nó por perto.
/// `bridge0` é a ponte Thunderbolt, e essa conta.
const VIRTUAL: [&str; 9] = ["utun", "awdl", "llw", "anpi", "ap", "gif", "stf", "feth", "vmenet"];

pub fn is_virtual(name: &str) -> bool {
    VIRTUAL.iter().any(|prefix| name.starts_with(prefix)) || name.strip_prefix("bridge").is_some_and(|number| number.len() > 1)
}

/// `kind` e `label` são o tipo e o nome que o sistema dá à placa.
fn classify(name: &str, kind: &str, label: &str) -> Medium {
    let lower = label.to_lowercase();
    // Um adaptador de rede USB leva a uma rede como outra qualquer: só conta o cabo direto.
    let direct = ["thunderbolt", "iphone", "ipad", "android", "rndis", "gadget"].iter().any(|word| lower.contains(word));
    match kind {
        "IEEE80211" => Medium { kind: "network", name: format!("Wi-Fi ({name})") },
        _ if direct && !lower.contains("ethernet") => Medium { kind: "usb", name: format!("USB ({name})") },
        _ => Medium { kind: "network", name: format!("Cabo ({name})") },
    }
}

#[cfg(target_os = "macos")]
pub use system::{medium_of, use_only};

#[cfg(target_os = "macos")]
mod system {
    use std::collections::BTreeMap;
    use std::num::NonZeroU32;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use objc2_core_foundation::{CFArray, CFRetained};
    use objc2_system_configuration::SCNetworkInterface;

    use super::{Medium, classify};

    /// Perguntar custa alguns milissegundos e pergunta-se a cada tentativa de ligação.
    const FRESH: Duration = Duration::from_secs(10);

    type Known = BTreeMap<String, (String, String)>;

    fn ask() -> Known {
        // SAFETY: a lista do sistema só tem placas de rede.
        let all: CFRetained<CFArray<SCNetworkInterface>> = unsafe { CFRetained::cast_unchecked(SCNetworkInterface::all()) };
        let text = |value: Option<CFRetained<objc2_core_foundation::CFString>>| value.map(|value| value.to_string()).unwrap_or_default();
        all.iter().map(|one| (text(one.bsd_name()), (text(one.interface_type()), text(one.localized_display_name())))).collect()
    }

    pub fn medium_of(name: &str) -> Medium {
        static KNOWN: Mutex<Option<(Instant, Known)>> = Mutex::new(None);
        let mut known = KNOWN.lock().unwrap();
        if known.as_ref().is_none_or(|(when, _)| when.elapsed() > FRESH) {
            *known = Some((Instant::now(), ask()));
        }
        let found = known.as_ref().and_then(|(_, all)| all.get(name));
        found.map_or_else(|| classify(name, "", ""), |(kind, label)| classify(name, kind, label))
    }

    /// Duas placas na mesma rede: sem isto o sistema usava sempre a mesma.
    pub fn use_only(socket: &socket2::Socket, name: &str, v4: bool) {
        let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
        let index = interfaces.iter().find(|one| one.name == name).and_then(|one| NonZeroU32::new(one.index?));
        let _ = if v4 { socket.bind_device_by_index_v4(index) } else { socket.bind_device_by_index_v6(index) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_cables_from_networks() {
        let kind = |name, kind, label| {
            let medium = classify(name, kind, label);
            (medium.kind, medium.name)
        };
        assert_eq!(kind("en0", "IEEE80211", "Wi-Fi"), ("network", "Wi-Fi (en0)".into()));
        assert_eq!(kind("bridge0", "Bridge", "Thunderbolt Bridge"), ("usb", "USB (bridge0)".into()));
        assert_eq!(kind("en7", "Ethernet", "iPhone USB"), ("usb", "USB (en7)".into()));
        for label in ["USB 10/100/1000 LAN", "Thunderbolt Ethernet Slot 1", ""] {
            assert_eq!(kind("en5", "Ethernet", label), ("network", "Cabo (en5)".into()), "{label}");
        }
    }

    #[test]
    fn skips_what_is_not_a_network() {
        assert!(["utun3", "awdl0", "bridge100", "ap1", "anpi0"].iter().all(|name| is_virtual(name)));
        assert!(!["en0", "bridge0", "en12"].iter().any(|name| is_virtual(name)));
    }
}
