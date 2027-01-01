//! Toca aqui o som de outro nó, sem janela nenhuma.
use std::time::Duration;

use tokio::sync::mpsc::{Sender, channel, error::TrySendError};
use tokio::time::Instant;

#[cfg(target_os = "macos")]
use super::mac::run;
#[cfg(not(target_os = "macos"))]
use super::rtp::run;

/// Sem som durante este tempo, larga-se a placa.
pub const QUIET: Duration = Duration::from_secs(3);
/// Falhou logo ao arrancar (falta o GStreamer, não há placa): só se volta a tentar passado isto. Cada
/// pacote, de 5 em 5 ms, lançava outro programa e enchia o registo.
const REST: Duration = Duration::from_secs(30);
/// Blocos de 5 ms à espera do leitor; o que não couber perde-se em vez de atrasar.
const WAITING: usize = 8;
/// Maior pacote de Opus possível.
const MAX_PACKET: usize = 1275;

#[derive(Default)]
pub struct Player {
    feed: Option<(Sender<Vec<u8>>, Instant)>,
    resting: Option<Instant>,
}

impl Player {
    /// `data`: instante (`u64`, µs) e um pacote de Opus.
    pub fn play(&mut self, data: Vec<u8>) {
        if !(9..=8 + MAX_PACKET).contains(&data.len()) {
            return;
        }
        if self.resting.is_some_and(|until| Instant::now() < until) {
            return;
        }
        let (feed, began) = self.feed.get_or_insert_with(|| (start(), Instant::now()));
        if let Err(TrySendError::Closed(_)) = feed.try_send(data) {
            // Por falta de som só acaba ao fim de `QUIET`: antes disso foi uma falha.
            self.resting = (began.elapsed() < QUIET).then(|| Instant::now() + REST);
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

    #[tokio::test(start_paused = true)]
    async fn a_player_that_cannot_start_rests_before_trying_again() {
        let packet = || vec![0; 20];
        let broken = || channel(1).0;
        let mut player = Player { feed: Some((broken(), Instant::now())), resting: None };
        player.play(packet());
        player.play(packet());
        assert!(player.feed.is_none(), "não volta a lançar nada logo a seguir");
        tokio::time::advance(REST).await;
        player.play(packet());
        assert!(player.feed.is_some());
        // Acabou depois de tocar, por falta de som: o próximo bloco recomeça logo.
        player = Player { feed: Some((broken(), Instant::now() - QUIET)), resting: None };
        player.play(packet());
        assert!(player.resting.is_none());
    }
}
