//! Toca aqui o som de outro nó, sem janela nenhuma.
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::{Receiver, Sender, channel, error::TrySendError};
use tokio::time::timeout;

use crate::phone::adb::command;

/// Sem som durante este tempo, larga-se a placa.
const QUIET: Duration = Duration::from_secs(3);
/// Blocos de 5 ms à espera do leitor; o que não couber perde-se em vez de atrasar.
const WAITING: usize = 8;
/// Maior pacote de Opus possível.
const MAX_PACKET: usize = 1275;

#[cfg(windows)]
const SINK: &str = "wasapi2sink low-latency=true sync=false";
#[cfg(not(windows))]
const SINK: &str = "pulsesink buffer-time=30000 latency-time=5000 sync=false";

const DECODE: &str = "fdsrc fd=0 do-timestamp=true ! application/x-rtp-stream,media=audio,clock-rate=48000,encoding-name=OPUS,payload=96 ! rtpstreamdepay ! rtpopusdepay ! queue leaky=downstream max-size-buffers=8 max-size-bytes=0 max-size-time=0 ! opusdec ! audioconvert ! audioresample";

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

fn start() -> Sender<Vec<u8>> {
    let (feed, packets) = channel(WAITING);
    tokio::spawn(async move {
        if let Err(problem) = run(packets).await {
            eprintln!("som de outro nó: {problem:#}");
        }
    });
    feed
}

async fn run(mut packets: Receiver<Vec<u8>>) -> Result<()> {
    let line = format!("{DECODE} ! {SINK}");
    let mut gst = command("gst-launch-1.0");
    gst.arg("-q").args(line.split_whitespace()).stdin(Stdio::piped()).stdout(Stdio::null());
    let mut running = gst.spawn().context("falta o GStreamer")?;
    let mut input = running.stdin.take().context("sem entrada")?;
    let mut order = 0;
    while let Ok(Some(data)) = timeout(QUIET, packets.recv()).await {
        input.write_all(&packet(order, &data)).await?;
        order = order.wrapping_add(1);
    }
    Ok(())
}

/// Um pacote RTP com o tamanho à frente (RFC 4571).
fn packet(order: u16, data: &[u8]) -> Vec<u8> {
    let (micros, opus) = data.split_at(8);
    let stamp = u64::from_be_bytes(micros.try_into().unwrap()).wrapping_mul(48) / 1000;
    let mut out = Vec::with_capacity(14 + opus.len());
    out.extend((12 + opus.len() as u16).to_be_bytes());
    out.extend([0x80, 96]);
    out.extend(order.to_be_bytes());
    out.extend((stamp as u32).to_be_bytes());
    out.extend(1u32.to_be_bytes());
    out.extend(opus);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_each_block() {
        let data = [&5000u64.to_be_bytes()[..], b"abc"].concat();
        assert_eq!(packet(7, &data), [&[0, 15, 0x80, 96, 0, 7, 0, 0, 0, 240, 0, 0, 0, 1][..], b"abc"].concat());
    }

    #[tokio::test]
    async fn ignores_what_cannot_be_sound() {
        let mut player = Player::default();
        for size in [0, 8, 8 + MAX_PACKET + 1, 1 << 20] {
            player.play(vec![0; size]);
        }
        assert!(player.feed.is_none());
    }
}
