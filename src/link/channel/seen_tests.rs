//! A imagem de um UAC não pode segurar os gestos que vão pelo mesmo canal, nem chegar fora de ordem.
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf, duplex, split};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{Instant, sleep, timeout};

use super::{Link, Medium};
use crate::wire::conn::{self, NETWORK, Secret};
use crate::wire::frames::{BUTTON, UAC_VIEW, code};

const PIECE: usize = 32 << 10;
/// No Windows uma pausa demora pelo menos uns 16 ms.
const PAUSE: Duration = Duration::from_millis(20);

/// Um sentido de um canal com este débito, em bytes por segundo.
async fn slow(mut from: ReadHalf<DuplexStream>, mut to: WriteHalf<DuplexStream>, rate: u64) {
    let (began, mut moved, mut buffer) = (Instant::now(), 0u64, [0; 1024]);
    while let Ok(size @ 1..) = from.read(&mut buffer).await {
        // O tempo parado não se acumula para gastar depois, fora o que uma pausa do sistema passa da conta.
        moved = moved.max(began.elapsed().saturating_sub(PAUSE).as_micros() as u64 * rate / 1_000_000) + size as u64;
        let ahead = Duration::from_micros(moved * 1_000_000 / rate).saturating_sub(began.elapsed());
        if ahead > PAUSE / 4 {
            sleep(ahead).await;
        }
        if to.write_all(&buffer[..size]).await.is_err() {
            return;
        }
    }
}

type Arrived = UnboundedReceiver<(u8, usize, u8, Instant)>;

async fn road(kind: &'static str, rate: u64) -> (Arc<Link>, Arc<Link>, Arrived) {
    let ((near, one), (two, far)) = (duplex(2 << 10), duplex(2 << 10));
    let ((one_reads, one_writes), (two_reads, two_writes)) = (split(one), split(two));
    tokio::spawn(slow(one_reads, two_writes, rate));
    tokio::spawn(slow(two_reads, one_writes, rate));
    let secret = |issuer| Secret { id: [1; 16], key: [2; 32], issuer };
    let caller = secret(true);
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &caller), conn::accept(Box::new(far), |_| Some(secret(false))));
    let ((near_reads, near_writes), (far_reads, far_writes, ..)) = (dialed.unwrap(), accepted.unwrap());
    let link = || Link::new(Medium { kind, name: "teste".into() }, "teste".into(), "teste".into(), false);
    let (a, b): (Arc<Link>, Arc<Link>) = (link(), link());
    a.pieces.store(true, Ordering::Relaxed);
    let (say, heard) = unbounded_channel();
    let (near, far) = (a.clone(), b.clone());
    tokio::spawn(async move { near.run(near_reads, near_writes, |_, _| ()).await });
    tokio::spawn(async move {
        far.run(far_reads, far_writes, move |kind, data| _ = say.send((kind, data.len(), data.first().copied().unwrap_or(0), Instant::now()))).await;
    });
    (a, b, heard)
}

/// Quanto demora um clique dado logo a seguir à imagem, e a imagem toda. `first`: como era, na fila dos gestos.
async fn click(kind: &'static str, rate: u64, pieces: u8, first: bool) -> (Duration, Duration) {
    let (near, _far, mut heard) = road(kind, rate).await;
    sleep(Duration::from_millis(50)).await;
    let began = Instant::now();
    for number in 0..pieces {
        let data = vec![number; PIECE];
        if first { near.queue.control(UAC_VIEW, data) } else { near.send(UAC_VIEW, data) }
    }
    sleep(Duration::from_millis(5)).await;
    let clicked = Instant::now();
    near.send(BUTTON, code(272, true));
    let (mut click, mut seen) = (None, vec![]);
    while click.is_none() || seen.len() < usize::from(pieces) {
        let (kind, size, number, at) = timeout(Duration::from_secs(20), heard.recv()).await.unwrap().unwrap();
        match kind {
            BUTTON => click = Some(at - clicked),
            UAC_VIEW => {
                assert_eq!(size, PIECE);
                seen.push((number, at));
            }
            _ => {}
        }
    }
    assert!(seen.iter().map(|(number, _)| *number).eq(0..pieces), "pela ordem");
    (click.unwrap(), seen.last().unwrap().1 - began)
}

#[tokio::test]
async fn a_click_goes_between_the_pieces_of_a_prompt() {
    let (click, whole) = click("bluetooth", 200_000, 3, false).await;
    assert!(click * 4 < whole, "o clique esperou {click:?} e a imagem demorou {whole:?}");
}

#[tokio::test]
#[ignore = "bancada manual: imprime tempos"]
async fn a_prompt_and_a_click_bench() {
    for (name, kind, rate) in [("Bluetooth 200 KB/s", "bluetooth", 200_000), ("rede 2 MB/s", "network", 2_000_000), ("internet 1 MB/s", "p2p", 1_000_000)] {
        for pieces in [3, 16] {
            for first in [true, false] {
                let (click, whole) = click(kind, rate, pieces, first).await;
                println!("{name}, {} KB, {}: clique {click:.0?}, imagem {whole:.0?}", usize::from(pieces) * 32, if first { "antes" } else { "agora" });
            }
        }
    }
}
