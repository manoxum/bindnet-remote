//! A fila de som entre o descodificador e a fonte do PipeWire: curta, com reserva e sem esperas.
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsRawFd;

/// 10 ms de som.
pub(super) const BLOCK: usize = 960;
/// Com mais do que isto à espera (30 ms), o que chega é largado: só atrasava a conversa. O
/// celular manda 20 ms de cada vez, e tem de caber um pacote inteiro com resto do anterior.
const WAITING: i32 = 3 * BLOCK as i32;
/// Duas páginas: numa só, um resto a meio dela já não deixava entrar mais nada.
const ROOM: i32 = 8192;

/// O agente tem um só fio: uma escrita que esperasse por quem grava parava também o rato e a imagem.
pub(super) fn prepare(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    let ready = unsafe { libc::fcntl(fd, libc::F_SETPIPE_SZ, ROOM) >= 0 && libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) >= 0 };
    if ready { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Entrega um bloco, ou larga-o se já há som a mais. Nunca espera; falha só quando já ninguém lê.
pub(super) fn offer(pipe: &mut (impl Write + AsRawFd), block: &[u8; BLOCK]) -> io::Result<()> {
    let held = waiting(pipe);
    if held > WAITING {
        return Ok(());
    }
    if held == 0 {
        // 10 ms de silêncio de reserva: sem ela, qualquer pacote atrasado cortava o som.
        put(pipe, &[0; BLOCK])?;
    }
    put(pipe, block)
}

/// Um bloco cabe todo ou não entra (é menor do que `PIPE_BUF`).
fn put(pipe: &mut impl Write, block: &[u8]) -> io::Result<()> {
    match pipe.write(block) {
        Err(error) if error.kind() != ErrorKind::WouldBlock => Err(error),
        _ => Ok(()),
    }
}

/// Octetos escritos que ainda ninguém leu.
fn waiting(pipe: &impl AsRawFd) -> i32 {
    let mut count = 0;
    unsafe { libc::ioctl(pipe.as_raw_fd(), libc::FIONREAD, &mut count) };
    count
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn a_whole_packet_fits_behind_what_is_left() {
        let (mut hear, mut say) = io::pipe().unwrap();
        prepare(&say).unwrap();
        let mut heard = [9; 2 * BLOCK];
        for packet in 1..50 {
            (0..2).for_each(|_| offer(&mut say, &[packet; BLOCK]).unwrap());
            assert_eq!(waiting(&say), WAITING);
            hear.read_exact(&mut heard).unwrap();
            // Primeiro o resto do pacote anterior (ou a reserva), depois este.
            assert!(heard[..BLOCK].iter().all(|byte| *byte == packet - 1) && heard[BLOCK..].iter().all(|byte| *byte == packet));
        }
    }

    #[test]
    fn it_never_waits_for_who_records() {
        let (mut hear, mut say) = io::pipe().unwrap();
        prepare(&say).unwrap();
        for read in [0, 2880, 100, 961, 3000, 1, 2879] {
            hear.read_exact(&mut vec![0; read]).unwrap();
            (0..20).for_each(|_| offer(&mut say, &[1; BLOCK]).unwrap());
            assert!((WAITING + 1..=WAITING + BLOCK as i32).contains(&waiting(&say)));
        }
        drop(hear);
        assert!(put(&mut say, &[1; BLOCK]).is_err());
    }
}
