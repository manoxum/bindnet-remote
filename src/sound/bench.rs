//! Bancada do atraso que o som acrescenta, sem placa nenhuma: um tom sintético (`audiotestsrc`)
//! entra no mesmo comprimir (`encode::ENCODE`) e no mesmo descomprimir (`rtp::DECODE`) usados com
//! uma pessoa a sério, mas liga-se ao `fdsink` em vez da placa — tudo por canos internos deste
//! processo, nunca ouvido e sem tocar em hardware nenhum.
//!
//! `cargo test --release sound_bench -- --ignored --nocapture`
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::encode::Encoder;
use super::rtp::{DECODE, packet};
use crate::screen::gdp::{self, Parcel};
use crate::screen::gst;
use crate::wire::frames;

/// Molduras de 5 ms: a 400 seguidas são 2 s de tom, como nos outros ensaios desta bancada.
const FRAMES: usize = 400;
/// PCM estéreo a 48 kHz depois do `opusdec`/`audioresample`: uma moldura de 5 ms.
const FRAME_BYTES: usize = 960;

fn report(label: &str, took: &mut [f64]) {
    took.sort_by(f64::total_cmp);
    let at = |part: f64| took[((took.len() - 1) as f64 * part) as usize];
    println!("{label}: mediana {:.2} ms, p95 {:.2} ms, p99 {:.2} ms ({} molduras)", at(0.5), at(0.95), at(0.99), took.len());
}

/// Mata e espera, para nunca deixar o GStreamer da bancada preso depois do ensaio.
async fn stop(mut child: tokio::process::Child) {
    let _ = child.kill().await;
    let _ = child.wait().await;
}

#[tokio::test]
#[ignore = "bancada manual: imprime o atraso que comprimir e descomprimir o som acrescentam"]
async fn sound_bench() {
    let mut encoder = Encoder::start("audiotestsrc wave=sine freq=1000 is-live=true", Stdio::null()).unwrap();
    let mut encoded = encoder.running.stdout.take().unwrap();

    let mut decoder = gst::launch(&format!("{DECODE} ! fdsink fd=1")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut decoder_in = decoder.stdin.take().unwrap();
    let mut decoded = decoder.stdout.take().unwrap();

    // Um canal só para os instantes de envio: o cano é FIFO, por isso o que sai primeiro do
    // descomprimir é sempre o que entrou primeiro.
    let (sent, mut arrived) = mpsc::unbounded_channel::<Instant>();

    let writer = tokio::spawn(async move {
        let mut order = 0u16;
        for _ in 0..FRAMES {
            match gdp::read(&mut encoded).await {
                Ok(Parcel::Unit(unit)) => {
                    let blob = frames::audio(unit.micros, &unit.data);
                    let at = Instant::now();
                    if let Err(problem) = decoder_in.write_all(&packet(order, &blob)).await {
                        eprintln!("bancada: escrita no descomprimir falhou: {problem:#}");
                        break;
                    }
                    let _ = sent.send(at);
                    order = order.wrapping_add(1);
                }
                Ok(Parcel::Caps(caps)) => eprintln!("bancada: formato do comprimir: {caps}"),
                Err(problem) => {
                    eprintln!("bancada: leitura do comprimir falhou: {problem:#}");
                    break;
                }
            }
        }
        eprintln!("bancada: escreveu {order} molduras no descomprimir");
    });

    let mut took = Vec::with_capacity(FRAMES);
    let mut pending = vec![0u8; FRAME_BYTES];
    while took.len() < FRAMES {
        match timeout(Duration::from_secs(5), decoded.read_exact(&mut pending)).await {
            Ok(Ok(_)) => {}
            Ok(Err(problem)) => {
                eprintln!("bancada: leitura do descomprimir falhou: {problem:#}");
                break;
            }
            Err(_) => {
                eprintln!("bancada: descomprimir não respondeu em 5 s");
                break;
            }
        }
        let Some(at) = arrived.recv().await else { break };
        took.push(at.elapsed().as_secs_f64() * 1e3);
    }

    writer.abort();
    stop(encoder.running).await;
    stop(decoder).await;

    assert!(!took.is_empty(), "nenhuma moldura chegou a sair do descomprimir");
    report("comprimir + descomprimir (sem rede)", &mut took);
}
