//! O som de outro nó entregue ao GStreamer, que o descomprime e toca.
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;

use super::player::QUIET;
use crate::screen::gst;

#[cfg(windows)]
const SINK: &str = "wasapi2sink low-latency=true sync=false";
#[cfg(not(windows))]
const SINK: &str = "pulsesink buffer-time=30000 latency-time=5000 sync=false";

/// Usada também pela bancada (`sound::bench`), que troca só o `SINK` por um cano interno.
pub(super) const DECODE: &str = "fdsrc fd=0 do-timestamp=true ! application/x-rtp-stream,media=audio,clock-rate=48000,encoding-name=OPUS,payload=96 ! rtpstreamdepay ! rtpopusdepay ! queue leaky=downstream max-size-buffers=8 max-size-bytes=0 max-size-time=0 ! opusdec ! audioconvert ! audioresample";

pub async fn run(mut packets: Receiver<Vec<u8>>) -> Result<()> {
    let line = format!("{DECODE} ! {SINK}");
    let mut running = gst::launch(&line).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().context(gst::MISSING)?;
    let mut input = running.stdin.take().context("sem entrada")?;
    let mut order = 0;
    while let Ok(Some(data)) = timeout(QUIET, packets.recv()).await {
        if input.write_all(&packet(order, &data)).await.is_err() {
            bail!(gst::explain(&line).await);
        }
        order = order.wrapping_add(1);
    }
    Ok(())
}

/// Um pacote RTP com o tamanho à frente (RFC 4571).
pub(super) fn packet(order: u16, data: &[u8]) -> Vec<u8> {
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
}
