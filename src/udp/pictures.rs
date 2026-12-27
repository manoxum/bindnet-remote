//! A imagem: um fluxo por cada imagem completa e as que dependem dela. Quando há uma completa
//! mais recente, o que falta das anteriores abandona-se nos dois lados.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Result, ensure};
use bindnet_p2p::quic::stream::follow;
use quinn::{Connection, RecvStream, SendStream};
use tokio::sync::mpsc::Sender;
use tokio::task::JoinSet;
use tokio::time::sleep;

use super::drip::Drip;
use crate::link::{Frame, Link, is_whole};
use crate::wire::frames::{MAX_FRAME, VIDEO};

const PICTURES: u8 = 1;
const HEAVY: u8 = 2;
/// De quanto em quanto se vê se a rede passou a levar mais.
const LOOK: Duration = Duration::from_millis(4);

/// Escreve ao ritmo da rede; `false` se a ligação ou o fluxo acabaram.
async fn pour(link: &Link, connection: &Connection, stream: &mut SendStream, bytes: &[u8]) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        follow(connection);
        tokio::select! {
            wrote = stream.write(&bytes[at..]) => match wrote {
                Ok(more) => {
                    link.moved(more);
                    at += more;
                }
                Err(_) => return false,
            },
            _ = sleep(LOOK) => {}
        }
    }
    true
}

/// Uma imagem que não é completa, aos poucos se for preciso.
async fn drip(link: &Link, connection: &Connection, stream: &mut SendStream, bytes: &[u8], drip: &mut Drip) -> bool {
    for piece in bytes.chunks(drip.piece()) {
        if !pour(link, connection, stream, piece).await {
            return false;
        }
        drip.turn(piece.len()).await;
    }
    true
}

async fn start(connection: &Connection, purpose: u8) -> Option<SendStream> {
    let mut stream = connection.open_uni().await.ok()?;
    let _ = stream.set_priority(if purpose == PICTURES { 1 } else { 0 });
    stream.write_all(&[purpose]).await.ok()?;
    Some(stream)
}

/// Envia as imagens e, sem elas, os ficheiros, até a ligação cair. `gestures`: a ligação que não pode
/// ficar à espera delas.
pub async fn send(link: &Link, connection: &Connection, gestures: &Connection) {
    let (mut picture, mut heavy, mut pace) = (None, None, Drip::new());
    loop {
        let frame = link.queue.heavy().await;
        let (kind, data) = &frame;
        link.carried(*kind, data);
        let mut head = (1 + data.len() as u32).to_be_bytes().to_vec();
        head.push(*kind);
        if *kind != VIDEO {
            if heavy.is_none() {
                heavy = start(connection, HEAVY).await;
            }
            let Some(stream) = &mut heavy else { return };
            if !(pour(link, connection, stream, &head).await && pour(link, connection, stream, data).await) {
                return;
            }
            continue;
        }
        if is_whole(&frame) {
            // Largar o fluxo termina-o: o que já lá está ainda segue.
            drop(picture.take());
            picture = start(connection, PICTURES).await;
        }
        let Some(stream) = &mut picture else { continue };
        pace.picture(data.len(), gestures.rtt());
        let whole = is_whole(&frame);
        let done = tokio::select! {
            biased;
            _ = link.queue.superseded() => None,
            done = async {
                pour(link, connection, stream, &head).await
                    && if whole { pour(link, connection, stream, data).await } else { drip(link, connection, stream, data, &mut pace).await }
            } => Some(done),
        };
        match done {
            Some(true) => {}
            // Há uma completa à espera: o resto desta e das anteriores já não interessa.
            None => {
                let _ = stream.reset(0u32.into());
                picture = None;
            }
            Some(false) if connection.close_reason().is_some() => return,
            Some(false) => picture = None,
        }
    }
}

/// Recebe todos os fluxos e entrega as molduras a `arrived`, até a ligação cair.
pub async fn receive(connection: &Connection, arrived: Sender<Frame>) {
    let (newest, mut reading, mut number) = (Arc::new(AtomicU64::new(0)), JoinSet::new(), 0);
    while let Ok(stream) = connection.accept_uni().await {
        number += 1;
        reading.spawn(read(stream, number, newest.clone(), arrived.clone()));
        while reading.try_join_next().is_some() {}
    }
}

async fn read(mut stream: RecvStream, number: u64, newest: Arc<AtomicU64>, arrived: Sender<Frame>) -> Result<()> {
    let mut purpose = [0];
    stream.read_exact(&mut purpose).await?;
    loop {
        let frame = frame(&mut stream).await?;
        if purpose[0] == PICTURES {
            // A primeira de cada fluxo é completa: com ela na mão, os fluxos anteriores acabaram.
            if newest.fetch_max(number, Ordering::Relaxed) > number {
                return Ok(());
            }
            ensure!(frame.0 == VIDEO, "só há imagens neste fluxo");
        }
        arrived.send(frame).await?;
    }
}

pub async fn frame(stream: &mut RecvStream) -> Result<Frame> {
    let mut head = [0; 5];
    stream.read_exact(&mut head).await?;
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    ensure!((1..=MAX_FRAME).contains(&size), "moldura inválida");
    let mut data = vec![0; size - 1];
    stream.read_exact(&mut data).await?;
    Ok((head[4], data))
}
