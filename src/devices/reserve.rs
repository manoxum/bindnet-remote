//! A fila de som entre o descodificador e a fonte do PipeWire: curta, com reserva e sem esperas.
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// 10 ms de som.
pub(super) const BLOCK: usize = 960;
const BLOCK_TIME: Duration = Duration::from_millis(10);
/// Com mais do que isto à espera (30 ms), o que chega é largado: só atrasava a conversa. O
/// celular manda 20 ms de cada vez, e tem de caber um pacote inteiro com resto do anterior.
const WAITING: i32 = 3 * BLOCK as i32;
/// O relógio do celular pode andar mais depressa: acima disto larga-se um bloco.
const AHEAD: Duration = Duration::from_millis(40);
/// Duas páginas: numa só, um resto a meio dela já não deixava entrar mais nada.
const ROOM: i32 = 8192;

/// O agente tem um só fio: uma escrita que esperasse por quem grava parava também o rato e a imagem.
pub(super) fn prepare(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    let ready = unsafe { libc::fcntl(fd, libc::F_SETPIPE_SZ, ROOM) >= 0 && libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) >= 0 };
    if ready { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Sabe até quando chega o som entregue. O tubo vazio não chega para o saber: quem lê leva-o
/// logo para a sua própria memória, e juntar silêncio de cada vez cortava um quarto do som.
pub(super) struct Reserve {
    ends: Instant,
}

impl Reserve {
    pub fn new(now: Instant) -> Reserve {
        Reserve { ends: now }
    }

    /// Entrega um bloco, ou larga-o se já há som a mais. Nunca espera; falha só quando já ninguém lê.
    pub fn offer(&mut self, pipe: &mut (impl Write + AsRawFd), block: &[u8; BLOCK], now: Instant) -> io::Result<()> {
        if waiting(pipe) > WAITING || self.ends > now + AHEAD {
            return Ok(());
        }
        if self.ends <= now {
            // O som acabou: silêncio de reserva, para o próximo pacote atrasado não o cortar.
            put(pipe, &[0; BLOCK])?;
            self.ends = now + BLOCK_TIME;
        }
        self.ends += BLOCK_TIME;
        put(pipe, block)
    }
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
    fn silence_only_enters_when_the_sound_ran_out() {
        let (mut hear, mut say) = io::pipe().unwrap();
        prepare(&say).unwrap();
        let mut now = Instant::now();
        let mut reserve = Reserve::new(now);
        let mut silent = 0;
        // Pacotes de 20 ms com 5 ms de atraso alternado; quem lê esvazia sempre o tubo.
        for packet in 0..100 {
            (0..2).for_each(|_| reserve.offer(&mut say, &[7; BLOCK], now).unwrap());
            let mut heard = vec![0; waiting(&say) as usize];
            hear.read_exact(&mut heard).unwrap();
            silent += heard.iter().filter(|byte| **byte == 0).count();
            now += Duration::from_millis(if packet % 2 == 0 { 25 } else { 15 });
        }
        assert_eq!(silent, BLOCK);
        now += Duration::from_millis(200);
        reserve.offer(&mut say, &[7; BLOCK], now).unwrap();
        assert_eq!(waiting(&say), 2 * BLOCK as i32);
    }

    #[test]
    fn it_never_waits_for_who_records() {
        let (hear, mut say) = io::pipe().unwrap();
        prepare(&say).unwrap();
        let mut now = Instant::now();
        let mut reserve = Reserve::new(now);
        for _ in 0..200 {
            reserve.offer(&mut say, &[1; BLOCK], now).unwrap();
            assert!(waiting(&say) <= WAITING + 2 * BLOCK as i32);
            now += BLOCK_TIME;
        }
        drop(hear);
        // Outro ensaio a lançar um programa fica por instantes com uma cópia do lado que lê.
        let refused = (0..200).any(|_| {
            put(&mut say, &[1; BLOCK]).is_err() || {
                std::thread::sleep(Duration::from_millis(5));
                false
            }
        });
        assert!(refused);
    }
}
