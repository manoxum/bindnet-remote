//! As placas deste computador e o que cada uma é.
use std::net::IpAddr;

use if_addrs::{IfAddr, Interface};

use crate::ipc::Cable;
use crate::link::Medium;

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{medium_of, use_only};
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{hotspot, medium_of};
mod known;
#[cfg(all(test, target_os = "linux"))]
mod tests;
pub use known::{known, read, watch};

/// Redes de contentores, máquinas virtuais e túneis: nunca levam a outro nó por perto.
#[cfg(not(target_os = "macos"))]
const VIRTUAL: [&str; 11] = ["bn-", "docker", "br-", "veth", "virbr", "vmnet", "vboxnet", "tun", "tap", "wg", "mob"];

#[cfg(target_os = "macos")]
fn virtual_name(name: &str) -> bool {
    mac::is_virtual(name)
}

#[cfg(not(target_os = "macos"))]
fn virtual_name(name: &str) -> bool {
    VIRTUAL.iter().any(|prefix| name.starts_with(prefix))
}

pub fn physical() -> Vec<Interface> {
    known().iter().filter(|i| is_physical(i)).cloned().collect()
}

fn is_physical(interface: &Interface) -> bool {
    !interface.is_loopback() && !virtual_name(&interface.name)
}

fn link_local(ip: &IpAddr) -> bool {
    matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local())
}

/// Endereços a anunciar. O IPv6 local só interessa num cabo direto entre dois computadores.
pub fn addresses() -> Vec<String> {
    let direct = |i: &Interface| medium_of(&i.name).kind == "usb";
    physical().iter().filter(|i| i.ip().is_ipv4() || (link_local(&i.ip()) && direct(i))).map(|i| i.ip().to_string()).collect()
}

/// Endereços deste computador nas redes dos contentores e afins.
pub fn bridges() -> Vec<String> {
    known().iter().filter(|i| virtual_name(&i.name) && !link_local(&i.ip())).map(|i| i.ip().to_string()).collect()
}

/// Redes por cabo USB, como `endereço/prefixo`.
pub fn cables() -> Vec<Cable> {
    let found = physical().into_iter().filter(|i| medium_of(&i.name).kind == "usb");
    found
        .filter_map(|i| match i.addr {
            IfAddr::V4(own) => Some(Cable { net: format!("{}/{}", own.ip, u32::from(own.netmask).count_ones()), kind: "usb" }),
            IfAddr::V6(_) => None,
        })
        .collect()
}

/// O endereço é de uma placa virtual deste computador: do outro lado está um contentor daqui.
pub fn is_virtual(all: &[Interface], local: &IpAddr) -> bool {
    !local.is_loopback() && !all.iter().any(|i| is_physical(i) && i.ip() == *local)
}

fn contains(interface: &Interface, target: &IpAddr) -> bool {
    match (&interface.addr, target) {
        (IfAddr::V4(own), IpAddr::V4(target)) => {
            let mask = u32::from(own.netmask);
            u32::from(own.ip) & mask == u32::from(*target) & mask && own.ip != *target
        }
        (IfAddr::V6(own), IpAddr::V6(target)) => own.ip.is_unicast_link_local() && target.is_unicast_link_local() && own.ip != *target,
        _ => false,
    }
}

/// Placas com ligação direta à rede do endereço; vazio se só se lá chega por um router.
pub fn towards(target: &IpAddr) -> Vec<Interface> {
    physical().into_iter().filter(|interface| contains(interface, target)).collect()
}

pub fn is_own(target: &IpAddr) -> bool {
    target.is_loopback() || known().iter().any(|i| i.ip() == *target)
}

/// A placa por onde passam os pacotes entre os dois.
#[cfg(target_os = "linux")]
pub fn name_between(local: &IpAddr, remote: &IpAddr) -> Option<String> {
    carrier(&physical(), local, remote).map(|i| i.name.clone())
}

/// A placa por onde se fala com `remote`. Quem está no hotspot também chega pelo endereço da placa de
/// cabo, mas os pacotes passam pelo rádio: vale a placa que tem o outro na sua rede.
fn carrier<'a>(all: &'a [Interface], local: &IpAddr, remote: &IpAddr) -> Option<&'a Interface> {
    let own = all.iter().find(|i| i.ip() == *local)?;
    if contains(own, remote) {
        return Some(own);
    }
    all.iter().find(|i| is_physical(i) && contains(i, remote)).or(Some(own))
}

/// Meio por onde se está ligado: decide-o a placa deste lado, nunca o que o outro diz. Só é cabo
/// direto com o outro na mesma rede da placa: para lá de um router já não se sabe o que há.
/// O próprio computador (127.0.0.1) não é meio nenhum: do cabo por adb trata `listener::cable`.
pub fn medium_between(all: &[Interface], local: &IpAddr, remote: &IpAddr) -> Medium {
    let Some(through) = carrier(all, local, remote) else { return Medium { kind: "network", name: "Rede".into() } };
    let medium = medium_of(&through.name);
    let direct = through.ip() == *local && (medium.kind != "usb" || contains(through, remote));
    if direct { medium } else { Medium { kind: "network", ..medium } }
}

#[cfg(not(target_os = "linux"))]
pub fn hotspot(_: &str, _: &str) -> bool {
    false
}

/// Só o que não deixa dúvidas: um adaptador de rede USB também traz «USB» no nome, e é rede.
#[cfg(windows)]
pub fn medium_of(name: &str) -> Medium {
    let lower = name.to_lowercase();
    let direct = !lower.contains("ethernet") && ["thunderbolt", "rndis", "remote ndis"].iter().any(|word| lower.contains(word));
    Medium { kind: if direct { "usb" } else { "network" }, name: name.into() }
}
