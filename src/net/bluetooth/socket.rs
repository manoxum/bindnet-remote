//! Os sockets RFCOMM, que a biblioteca padrão não conhece.
use std::io::{Error, Result};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use tokio::net::UnixStream;

use super::CHANNEL;

const RFCOMM: i32 = 3;

#[repr(C)]
struct Address {
    family: libc::sa_family_t,
    device: [u8; 6],
    channel: u8,
}

fn check(result: i32) -> Result<i32> {
    if result < 0 { Err(Error::last_os_error()) } else { Ok(result) }
}

fn socket() -> Result<OwnedFd> {
    let fd = check(unsafe { libc::socket(libc::AF_BLUETOOTH, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, RFCOMM) })?;
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // O que se aceita herda-o de quem escuta só nalgumas famílias: `listen` volta a pedi-lo.
    hold(&fd);
    Ok(fd)
}

/// Pouco no núcleo: por omissão cabem lá mais de 200 KB, um segundo inteiro de Bluetooth à frente de
/// cada tecla. O núcleo dobra o valor, porque conta também as estruturas dele.
static AHEAD: libc::c_int = 4 << 10;

fn hold(fd: &OwnedFd) {
    unsafe { libc::setsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_SNDBUF, (&raw const AHEAD).cast(), size_of_val(&AHEAD) as _) };
}

fn address(device: [u8; 6]) -> (Address, libc::socklen_t) {
    (Address { family: libc::AF_BLUETOOTH as _, device, channel: CHANNEL }, size_of::<Address>() as _)
}

/// «00:11:…» na ordem em que o núcleo a guarda.
fn parse(text: &str) -> Option<[u8; 6]> {
    let mut bytes = text.split(':').map(|part| u8::from_str_radix(part, 16).ok()).collect::<Option<Vec<_>>>()?;
    bytes.reverse();
    bytes.try_into().ok()
}

/// Leitura e escrita num socket são iguais seja qual for a família: o tokio só vê um fluxo.
pub fn stream(fd: OwnedFd) -> Result<UnixStream> {
    let stream = std::os::unix::net::UnixStream::from(fd);
    stream.set_nonblocking(true)?;
    UnixStream::from_std(stream)
}

pub async fn dial(device: &str) -> Result<UnixStream> {
    let device = parse(device).ok_or_else(|| Error::other("endereço Bluetooth inválido"))?;
    let connected = tokio::task::spawn_blocking(move || {
        let fd = socket()?;
        let patience = libc::timeval { tv_sec: 8, tv_usec: 0 };
        unsafe { libc::setsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_SNDTIMEO, (&raw const patience).cast(), size_of_val(&patience) as _) };
        let (target, size) = address(device);
        check(unsafe { libc::connect(fd.as_raw_fd(), (&raw const target).cast(), size) })?;
        Ok::<_, Error>(fd)
    });
    stream(connected.await.map_err(Error::other)??)
}

pub fn listen(accepted: &tokio::sync::mpsc::Sender<(OwnedFd, String)>) -> Result<()> {
    let fd = socket()?;
    let (own, size) = address([0; 6]);
    check(unsafe { libc::bind(fd.as_raw_fd(), (&raw const own).cast(), size) })?;
    check(unsafe { libc::listen(fd.as_raw_fd(), 2) })?;
    loop {
        let (mut from, mut size) = address([0; 6]);
        let client = check(unsafe { libc::accept4(fd.as_raw_fd(), (&raw mut from).cast(), &mut size, libc::SOCK_CLOEXEC) })?;
        let client = unsafe { OwnedFd::from_raw_fd(client) };
        hold(&client);
        let device: Vec<String> = from.device.iter().rev().map(|byte| format!("{byte:02X}")).collect();
        if accepted.blocking_send((client, device.join(":"))).is_err() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn address_is_little_endian() {
        assert_eq!(super::parse("00:11:22:33:44:55"), Some([0x55, 0x44, 0x33, 0x22, 0x11, 0x00]));
        assert_eq!(super::parse("00:11:22"), None);
    }

    /// Numa família que não precisa de rádio: a opção é a mesma.
    #[test]
    fn little_waits_in_the_kernel() {
        use std::os::fd::{AsRawFd, OwnedFd};
        let fd = OwnedFd::from(std::os::unix::net::UnixStream::pair().unwrap().0);
        super::hold(&fd);
        let (mut value, mut size) = (0i32, 4);
        unsafe { libc::getsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_SNDBUF, (&raw mut value).cast(), &mut size) };
        assert!((1..=16 << 10).contains(&value), "{value}");
    }
}
