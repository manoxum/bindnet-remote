//! Um fio só para a placa gráfica: codifica uma imagem de cada vez, quando a rede tem espaço.
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::super::{Media, Output, pace::Pace};
use super::capture::Capture;
use super::convert::Converter;
use super::device;
use super::encoder::Encoder;
use super::meter::Meter;
use super::mft::Shape;
use super::pointer::Pointer;
use crate::input::{Extension, Host, Source};
use crate::screen::size::fit;
use crate::wire::messages::ViewRequest;

/// De quanto em quanto se vê se o ecrã já mudou.
const LOOK: Duration = Duration::from_millis(2);

/// Mostra este computador até o futuro ser largado, a `rate` kbit/s no máximo.
pub async fn share(host: Arc<Host>, request: ViewRequest, rate: u32, output: Output, pace: Arc<Pace>, _: Option<&Arc<Extension>>) {
    match host.screen().await {
        Ok(source) => share_source(source, request, rate, output, pace).await,
        Err(problem) => drop(output.send(Media::Problem(format!("{problem:#}")))),
    }
}

/// Mostra uma origem já escolhida: o ecrã ou uma só janela.
pub async fn share_source(source: Source, request: ViewRequest, rate: u32, output: Output, pace: Arc<Pace>) {
    let (room, rooms) = channel();
    let (sent, mut done) = unbounded_channel();
    let (theirs, paced) = (output.clone(), pace.clone());
    let spawned = thread::Builder::new().name("ecra".into()).spawn(move || {
        if let Err(problem) = video(&source.element, request, rate, &theirs, &paced, &rooms, &sent) {
            let _ = theirs.send(Media::Problem(format!("a captura do ecrã parou: {problem:#}")));
        }
    });
    if let Err(problem) = spawned {
        let _ = output.send(Media::Problem(problem.to_string()));
        return;
    }
    // Largar este futuro fecha `room`, e o fio acaba.
    loop {
        pace.room().await;
        if room.send(()).is_err() || done.recv().await.is_none() {
            return std::future::pending().await;
        }
    }
}

fn video(what: &str, request: ViewRequest, rate: u32, output: &Output, pace: &Pace, rooms: &Receiver<()>, sent: &UnboundedSender<()>) -> Result<()> {
    let _runtime = device::Runtime::start()?;
    let (card, context) = device::create()?;
    let mut capture = Capture::start(&card, what, !request.pointer)?;
    let fps = request.fps.clamp(5, 60);
    let size = fit(request.width, (capture.size().0.into(), capture.size().1.into()));
    let shape = Shape { size, fps, rate: rate.min(size.0 * 11) };
    let mut encoder = Encoder::open(&card, &context, shape)?;
    let mut from = capture.size();
    let mut converter = Converter::new(&card, &context, from, size)?;
    output.send(Media::Info { width: size.0, height: size.1 })?;
    let by = if encoder.on_card() { "placa gráfica" } else { "processador" };
    eprintln!("ecra: {}x{} captado em {}x{}, {fps} img/s, até {} kbit/s, codificado: {by}", size.0, size.1, from.0, from.1, shape.rate);
    let mut meter = Meter::new();
    let mut pointer = request.pointer.then(|| Pointer::new(output));
    let (start, gap) = (Instant::now(), Duration::from_secs(1) / fps);
    let mut last: Option<Instant> = None;
    while rooms.recv().is_ok() {
        loop {
            thread::sleep(last.map_or(Duration::ZERO, |at| gap.saturating_sub(at.elapsed())));
            if let Some(pointer) = &mut pointer {
                pointer.tell(output);
            }
            let Some((frame, picture)) = capture.newest()? else {
                if rooms.try_recv() == Err(TryRecvError::Disconnected) {
                    return Ok(());
                }
                thread::sleep(LOOK);
                continue;
            };
            if capture.size() != from {
                from = capture.size();
                converter = Converter::new(&card, &context, from, size)?;
            }
            let captured = frame.SystemRelativeTime()?.Duration;
            let before = Instant::now();
            let ready = converter.convert(&picture)?;
            drop(frame);
            let converted = before.elapsed();
            last = Some(Instant::now());
            let micros = start.elapsed().as_micros() as u64;
            let before = Instant::now();
            let units = encoder.encode(&ready, micros)?;
            let encoded = before.elapsed();
            if units.is_empty() {
                continue;
            }
            meter.picture(captured, converted, encoded, units.iter().map(|(_, data)| data.len()).sum());
            for (key, mut data) in units {
                if key && !has_parameters(&data) {
                    data.splice(0..0, encoder.header());
                }
                pace.handed();
                output.send(Media::Video { key, micros, data: Arc::new(data) }).map_err(|_| anyhow!("já ninguém vê"))?;
            }
            break;
        }
        if sent.send(()).is_err() {
            break;
        }
    }
    Ok(())
}

/// Se a imagem já traz o SPS (tipo 7) antes da primeira fatia.
fn has_parameters(data: &[u8]) -> bool {
    data.windows(4).take(64).any(|at| at[..3] == [0, 0, 1] && at[3] & 31 == 7)
}
