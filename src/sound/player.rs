//! Toca aqui o som de outro nó, sem janela nenhuma.
use std::time::Duration;

use tokio::sync::mpsc::{Sender, channel, error::TrySendError};

#[cfg(target_os = "macos")]
use super::mac::run;
#[cfg(not(target_os = "macos"))]
use super::rtp::run;

/// Sem som durante este tempo, larga-se a placa.
pub const QUIET: Duration = Duration::from_secs(3);
/// Blocos de 5 ms à espera do leitor; o que não couber perde-se em vez de atrasar.
const WAITING: usize = 8;
/// Maior pacote de Opus possível.
const MAX_PACKET: usize = 1275;

#[derive(Default)]
pub struct Player {
    feed: Option<Sender<Vec<u8>>>,
}

impl Player {
    /// `data`: instante (`u64`, µs) e um pacote de Opus.
    pub fn play(&mut self, data: Vec<u8>) {
        if !(9..=8 + MAX_PACKET).contains(&data.len()) {
            return;
        }
        let feed = self.feed.get_or_insert_with(start);
        if let Err(TrySendError::Closed(_)) = feed.try_send(data) {
            self.feed = None;
        }
    }
}

/// Quantos nós se estão a ouvir aqui agora.
#[cfg(windows)]
static PLAYING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
pub fn playing() -> bool {
    PLAYING.load(std::sync::atomic::Ordering::Relaxed) > 0
}

fn start() -> Sender<Vec<u8>> {
    let (feed, packets) = channel(WAITING);
    tokio::spawn(async move {
        #[cfg(windows)]
        PLAYING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Err(problem) = run(packets).await {
            eprintln!("som de outro nó: {problem:#}");
        }
        #[cfg(windows)]
        PLAYING.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    });
    feed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ignores_what_cannot_be_sound() {
        let mut player = Player::default();
        for size in [0, 8, 8 + MAX_PACKET + 1, 1 << 20] {
            player.play(vec![0; size]);
        }
        assert!(player.feed.is_none());
    }
}
