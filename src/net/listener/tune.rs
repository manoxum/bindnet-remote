//! O que se pede ao núcleo para cada ligação.
use tokio::net::TcpStream;

/// O que pode estar no núcleo por enviar. Mais do que isto fica à frente das teclas: no hotspot, 16 KiB
/// são perto de cinco milissegundos.
const FAR: i32 = 16 << 10;
const NEAR: i32 = 8 << 10;
const CABLE: i32 = 4 << 10;

/// Pouco no núcleo: o que ainda não saiu espera na nossa fila, onde as teclas passam à
/// frente. A marca põe os pacotes na fila de voz do Wi-Fi.
pub fn tune(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    hold(stream, FAR);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        set(stream, libc::IPPROTO_IP, libc::IP_TOS, 0xB8);
        // Num socket IPv4 falha e não faz diferença; em IPv6 a de cima não conta.
        set(stream, libc::IPPROTO_IPV6, libc::IPV6_TCLASS, 0xB8);
    }
}

/// O mesmo, já a saber por onde passa.
pub fn tune_for(stream: &TcpStream, kind: &str, hotspot: bool) {
    match kind {
        "usb" => hold(stream, CABLE),
        _ if hotspot => hold(stream, NEAR),
        _ => {}
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn set(stream: &TcpStream, level: libc::c_int, name: libc::c_int, value: libc::c_int) {
    use std::os::fd::AsRawFd;
    unsafe { libc::setsockopt(stream.as_raw_fd(), level, name, (&raw const value).cast(), size_of_val(&value) as _) };
}

#[cfg(target_os = "linux")]
use libc::TCP_NOTSENT_LOWAT;
// A libc ainda não a traz para o macOS (netinet/tcp.h).
#[cfg(target_os = "macos")]
const TCP_NOTSENT_LOWAT: libc::c_int = 0x201;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn hold(stream: &TcpStream, bytes: i32) {
    set(stream, libc::IPPROTO_TCP, TCP_NOTSENT_LOWAT, bytes);
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn hold(_: &TcpStream, _: i32) {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::os::fd::AsRawFd;

    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn a_cable_keeps_less_in_the_kernel() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let held = || {
            let (mut value, mut size) = (0i32, 4);
            unsafe { libc::getsockopt(stream.as_raw_fd(), libc::IPPROTO_TCP, TCP_NOTSENT_LOWAT, (&raw mut value).cast(), &mut size) };
            value
        };
        tune(&stream);
        tune_for(&stream, "network", false);
        assert_eq!(held(), FAR);
        tune_for(&stream, "network", true);
        assert_eq!(held(), NEAR);
        tune_for(&stream, "usb", false);
        assert_eq!(held(), CABLE);
    }
}
