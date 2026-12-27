use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use quinn::Connection;
use tokio::sync::Notify;
use tokio::sync::mpsc::{Receiver, UnboundedReceiver, channel, unbounded_channel};
use tokio::time::{Instant, sleep_until, timeout};

use super::gestures::Gestures;
use super::pictures;
use super::session::Session;
use super::sound::{Hearing, Speaking};
use crate::link::{Frame, Link};
use crate::wire::frames::{AUDIO, SPEAKER};

/// Primeiro byte de cada pacote solto.
const GESTURES: u8 = 1;
const SOUND: u8 = 2;
/// O som da placa Bindnet, que tem a sua própria conta.
const CARD: u8 = 3;
/// No lugar de um gesto que não cabe num pacote (texto copiado, apresentação): segue à parte,
/// por um fluxo, e entrega-se nesta posição.
const LONG: u8 = 62;
/// Gestos à espera de um desses; com mais, o outro lado não está a cumprir.
const MAX_WAITING: usize = 4096;
/// Depois de uma perda, o som vai repetido durante este tempo.
const LOSSY: Duration = Duration::from_secs(10);

/// Serve o canal até cair; `receive` é chamado por ordem.
pub async fn run(link: &Link, session: Session, mut receive: impl FnMut(u8, Vec<u8>)) {
    let (gestures, news) = (Mutex::new(Gestures::default()), Notify::new());
    let ((long, longs), (arrived, arriving), (longer, long_ones)) = (unbounded_channel(), channel(16), channel(16));
    // Primeiro os gestos: a cada volta tudo isto se vê por ordem, e a imagem dá trabalho.
    tokio::select! {
        biased;
        _ = say(link, &session, &gestures, &news, |frame| drop(long.send(frame))) => {}
        _ = hear(link, &session, &gestures, &news, arriving, long_ones, &mut receive) => {}
        _ = write_long(&session.gestures, longs) => {}
        _ = read_long(&session.gestures, longer) => {}
        _ = pictures::send(link, &session.pictures, &session.gestures) => {}
        _ = pictures::receive(&session.pictures, arrived) => {}
        _ = link.closing() => {}
        _ = link.ping() => {}
    }
    link.ended();
}

/// Envia gestos e som logo que há, e repete o que ficou por confirmar.
async fn say(link: &Link, session: &Session, gestures: &Mutex<Gestures>, news: &Notify, long: impl Fn(Frame)) {
    let (mut speaking, mut card, mut lost, mut lossy) = (Speaking::default(), Speaking::default(), 0, None::<Instant>);
    let connection = &session.gestures;
    let send = |kind: u8, packet: Vec<u8>| {
        link.moved(packet.len());
        let _ = connection.send_datagram([&[kind][..], &packet].concat().into());
    };
    loop {
        let (full, again) = {
            let gestures = gestures.lock().unwrap();
            (gestures.full(), gestures.again())
        };
        tokio::select! {
            biased;
            (kind, data) = link.queue.urgent(full) => {
                link.carried(kind, &data);
                if kind == AUDIO || kind == SPEAKER {
                    let now = connection.stats().path.lost_packets + session.pictures.stats().path.lost_packets;
                    if now > std::mem::replace(&mut lost, now) {
                        lossy = Some(Instant::now());
                    }
                    let room = connection.max_datagram_size().unwrap_or(1000).saturating_sub(1);
                    let (mark, voice) = if kind == AUDIO { (SOUND, &mut speaking) } else { (CARD, &mut card) };
                    send(mark, voice.compose(data, lossy.is_some_and(|at| at.elapsed() < LOSSY), room));
                    continue;
                }
                let mut gestures = gestures.lock().unwrap();
                if Gestures::fits(&data) {
                    gestures.push(kind, data);
                } else {
                    long((kind, data));
                    gestures.push(LONG, vec![]);
                }
            }
            _ = news.notified() => {}
            _ = sleep_until(again.unwrap_or_else(Instant::now)), if again.is_some() => {}
        }
        if let Some(packet) = gestures.lock().unwrap().compose(connection.rtt()) {
            send(GESTURES, packet);
        }
    }
}

async fn write_long(connection: &Connection, mut longs: UnboundedReceiver<Frame>) {
    let Ok(mut stream) = connection.open_uni().await else { return };
    while let Some((kind, data)) = longs.recv().await {
        let head = [&(1 + data.len() as u32).to_be_bytes()[..], &[kind]].concat();
        if stream.write_all(&head).await.is_err() || stream.write_all(&data).await.is_err() {
            return;
        }
    }
}

async fn read_long(connection: &Connection, arrived: tokio::sync::mpsc::Sender<Frame>) {
    // Só nasce com o primeiro gesto longo.
    let Ok(mut stream) = connection.accept_uni().await else { return };
    while let Ok(frame) = pictures::frame(&mut stream).await {
        if arrived.send(frame).await.is_err() {
            return;
        }
    }
}

async fn hear(
    link: &Link,
    session: &Session,
    gestures: &Mutex<Gestures>,
    news: &Notify,
    mut pictures: Receiver<Frame>,
    mut longs: Receiver<Frame>,
    receive: &mut impl FnMut(u8, Vec<u8>),
) {
    let (mut hearing, mut card, mut waiting) = (Hearing::default(), Hearing::default(), VecDeque::<Frame>::new());
    loop {
        let next = async {
            let held = waiting.front().is_some_and(|(kind, _)| *kind == LONG);
            tokio::select! {
                biased;
                packet = session.gestures.read_datagram() => {
                    let packet = packet.ok()?;
                    match packet.split_first()? {
                        (&GESTURES, packet) => {
                            // Um pacote malformado não vale nada, nem como sinal de vida.
                            let Some(found) = gestures.lock().unwrap().read(packet) else { return Some(vec![]) };
                            news.notify_one();
                            waiting.extend(found);
                        }
                        (&SOUND, packet) => return Some(hearing.frames(AUDIO, packet)),
                        (&CARD, packet) => return Some(card.frames(SPEAKER, packet)),
                        _ => {}
                    }
                }
                Some(long) = longs.recv(), if held => waiting[0] = long,
                picture = pictures.recv() => return Some(vec![picture?]),
            }
            let ready = waiting.iter().position(|(kind, _)| *kind == LONG).unwrap_or(waiting.len());
            (waiting.len() - ready < MAX_WAITING).then(|| waiting.drain(..ready).collect())
        };
        let Ok(Some(frames)) = timeout(link.patience(), next).await else { return };
        frames.into_iter().for_each(|(kind, data)| link.arrived(kind, data, receive));
    }
}
