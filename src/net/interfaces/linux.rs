//! O que o núcleo diz de cada placa.
use std::ffi::c_int;
use std::fs::{read_dir, read_link, read_to_string};
use std::os::fd::AsRawFd;
use std::path::Path;

use crate::link::Medium;

/// Redes por USB: tanto as traz um celular como um adaptador de rede.
const SHARED: [&str; 3] = ["rndis_host", "cdc_ncm", "cdc_ether"];
/// Só aparecem com o outro aparelho na ponta do cabo.
const DIRECT: [&str; 2] = ["ipheth", "thunderbolt-net"];

pub fn medium_of(name: &str) -> Medium {
    let device = format!("/sys/class/net/{name}");
    let driver = read_link(format!("{device}/device/driver")).unwrap_or_default();
    let driver = driver.file_name().unwrap_or_default().to_string_lossy();
    if Path::new(&format!("{device}/wireless")).exists() {
        Medium { kind: "network", name: format!("Wi-Fi ({name})") }
    } else if DIRECT.contains(&&*driver) || SHARED.contains(&&*driver) && is_android(&Path::new(&device).join("device/..")) {
        Medium { kind: "usb", name: format!("USB ({name})") }
    } else {
        Medium { kind: "network", name: format!("Cabo ({name})") }
    }
}

/// O aparelho USB desta placa também atende o adb: é um celular na ponta do cabo, não um adaptador.
fn is_android(device: &Path) -> bool {
    let says = |part: &Path, name: &str, value: &str| read_to_string(part.join(name)).is_ok_and(|text| text.trim() == value);
    let parts = read_dir(device).into_iter().flatten().flatten().map(|part| part.path());
    parts.into_iter().any(|part| says(&part, "bInterfaceClass", "ff") && says(&part, "bInterfaceSubClass", "42") && says(&part, "bInterfaceProtocol", "01"))
}

/// O caminho passa pelo hotspot de um dos dois: a placa daqui é a que o emite, ou o outro nó é o
/// router do Wi-Fi a que este se ligou.
pub fn hotspot(path: &str, remote: &str) -> bool {
    let local = path.split('|').find(|end| *end != remote).and_then(|end| end.parse().ok());
    let (Some(local), Ok(target)) = (local, remote.parse()) else { return false };
    let Some(name) = super::carrier(&super::known(), &local, &target).map(|through| through.name.clone()) else { return false };
    if !Path::new(&format!("/sys/class/net/{name}/wireless")).exists() {
        return false;
    }
    emits(&name) || read_to_string("/proc/net/route").is_ok_and(|routes| is_router(&routes, &name, remote))
}

/// A placa está em modo de ponto de acesso.
fn emits(name: &str) -> bool {
    const SIOCGIWMODE: u32 = 0x8B07;
    const MASTER: u32 = 3;
    // `struct iwreq`: o nome da placa e, na união de 16 bytes, o modo.
    let mut request = [0u32; 8];
    let bytes = name.as_bytes();
    if bytes.len() >= 16 {
        return false;
    }
    let Ok(socket) = std::net::UdpSocket::bind("127.0.0.1:0") else { return false };
    // SAFETY: `request` tem os 32 bytes de `struct iwreq` e o nome cabe nos primeiros 16, com o zero no fim.
    let asked: c_int = unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), request.as_mut_ptr().cast(), bytes.len());
        libc::ioctl(socket.as_raw_fd(), SIOCGIWMODE as _, request.as_mut_ptr())
    };
    asked == 0 && request[4] == MASTER
}

/// «placa destino gateway …», em hexadecimal e com os bytes ao contrário.
fn is_router(routes: &str, name: &str, remote: &str) -> bool {
    let Ok(remote) = remote.parse::<std::net::Ipv4Addr>() else { return false };
    routes.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let (interface, to, gateway) = (fields.next(), fields.next(), fields.next());
        let gateway = gateway.and_then(|gateway| u32::from_str_radix(gateway, 16).ok());
        interface == Some(name) && to == Some("00000000") && gateway.is_some_and(|gateway| gateway.to_le_bytes() == remote.octets())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_phone_makes_a_shared_network_a_cable() {
        let device = std::env::temp_dir().join(format!("bindnet-usb-{}", std::process::id()));
        let part = |number: u8, class: &str, sub: &str, protocol: &str| {
            let part = device.join(format!("3-4:1.{number}"));
            std::fs::create_dir_all(&part).unwrap();
            for (name, value) in [("bInterfaceClass", class), ("bInterfaceSubClass", sub), ("bInterfaceProtocol", protocol)] {
                std::fs::write(part.join(name), format!("{value}\n")).unwrap();
            }
        };
        assert!(!is_android(&device), "aparelho que já saiu");
        part(0, "e0", "01", "03");
        part(1, "0a", "00", "00");
        assert!(!is_android(&device), "um adaptador de rede");
        part(2, "ff", "42", "01");
        assert!(is_android(&device));
        std::fs::remove_dir_all(device).unwrap();
    }

    #[test]
    fn knows_the_router_of_the_wifi() {
        let routes = "Iface\tDestination\tGateway\nwlan0\t00000000\t0100000A\t0003\nwlan0\t0000000A\t00000000\t0001\n";
        assert!(is_router(routes, "wlan0", "10.0.0.1"));
        assert!(!is_router(routes, "wlan0", "10.0.0.2") && !is_router(routes, "eth0", "10.0.0.1") && !is_router("", "wlan0", "x"));
    }
}
