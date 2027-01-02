//! Um fio só para a placa gráfica: uma imagem de cada vez, quando a rede tem espaço.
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
use super::encoder::{Encoder, Shape};
use super::meter::Meter;
use super::pointer::Pointer;
use super::veil::Veil;
use crate::input::{Extension, Host, Source};
use crate::screen::size::fit;
use crate::wire::messages::ViewRequest;

// De quanto em quanto se olha; parado, repete-se a imagem (há quem só a mostre com a seguinte).
const LOOK: Duration = Duration::from_millis(2);
const REPEAT: Duration = Duration::from_millis(100);
const AGAIN: u8 = 3;
// Pausa fixa antes de recriar a placa gráfica depois de a perder, para não martelar o
// controlador se falhar em rajada; não cresce a cada tentativa, o caso é raro.
const RECOVER: Duration = Duration::from_millis(700);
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
            // Trocada por outra, também acaba em erro: já ninguém a vê.
            if !theirs.is_closed() {
                eprintln!("ecra: a captura parou: {problem:#}");
            }
            let _ = theirs.send(Media::Problem(format!("a captura do ecrã parou: {problem:#}")));
        }
    });
    if let Err(problem) = spawned {
        let _ = output.send(Media::Problem(problem.to_string()));
        return;
    }
    loop {
        // Largar este futuro fecha `room`, e o fio acaba.
        pace.room().await;
        if room.send(()).is_err() || done.recv().await.is_none() {
            // O fio já saiu por conta própria (erro fatal, que não é da família
            // DEVICE_REMOVED/RESET/HUNG — essa recupera-se sozinha dentro de `video()` e nunca
            // chega aqui): largar `output` em vez de ficar pendurado fecha o canal, para quem
            // espera (`runner::run()`) ver o fim e limpar a `Cast`. Um pedido novo com os mesmos
            // parâmetros abre então uma captura nova, em vez de se juntar a uma morta.
            return;
        }
    }
}

fn video(what: &str, request: ViewRequest, rate: u32, output: &Output, pace: &Pace, rooms: &Receiver<()>, sent: &UnboundedSender<()>) -> Result<()> {
    let _runtime = device::Runtime::start()?;
    // A linha do tempo das imagens não recua nem com a placa gráfica a recriar-se a meio.
    let start = Instant::now();
    let mut first = true;
    loop {
        match play(what, &request, rate, output, pace, rooms, sent, start, first) {
            Ok(()) => return Ok(()),
            Err(problem) if device::is_device_lost(&problem) => {
                eprintln!("ecra: o controlador removeu ou reiniciou a placa gráfica — a recuperar em {} ms…", RECOVER.as_millis());
                thread::sleep(RECOVER);
                first = false;
            }
            Err(problem) => return Err(problem),
        }
    }
}

/// Uma sessão com a placa gráfica: recriada do zero sempre que `video` recupera de a perder.
#[allow(clippy::too_many_arguments)]
fn play(
    what: &str,
    request: &ViewRequest,
    rate: u32,
    output: &Output,
    pace: &Pace,
    rooms: &Receiver<()>,
    sent: &UnboundedSender<()>,
    start: Instant,
    first: bool,
) -> Result<()> {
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
    if first {
        eprintln!("ecra: {}x{} captado em {}x{}, {fps} img/s, até {} kbit/s, codificado: {by}", size.0, size.1, from.0, from.1, shape.rate);
    } else {
        eprintln!("ecra: recuperado depois da perda da placa gráfica, {}x{} em {}x{}, codificado: {by}", size.0, size.1, from.0, from.1);
    }
    let (mut meter, mut veil) = (Meter::new(), Veil::new(what));
    let mut pointer = request.pointer.then(|| Pointer::new(output, what));
    let gap = Duration::from_secs(1) / fps;
    let mut last: Option<Instant> = None;
    let (mut held, mut again, mut shown) = (None, 0, !first);
    while rooms.recv().is_ok() {
        loop {
            thread::sleep(last.map_or(Duration::ZERO, |at| gap.saturating_sub(at.elapsed())));
            if let Some(pointer) = &mut pointer {
                pointer.tell(output, &capture);
            }
            let Some((frame, picture)) = capture.newest()? else {
                if again > 0
                    && last.is_some_and(|at| at.elapsed() >= REPEAT)
                    && let Some(ready) = &held
                {
                    (again, last) = (again - 1, Some(Instant::now()));
                    let micros = start.elapsed().as_micros() as u64;
                    let units = encoder.encode(ready, micros)?;
                    if !units.is_empty() {
                        deliver(&encoder, units, micros, output, pace)?;
                        break;
                    }
                }
                veil.silent();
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
            if shown {
                veil.look(&card, &context, &picture);
            }
            drop(frame);
            let converted = before.elapsed();
            last = Some(Instant::now());
            let micros = start.elapsed().as_micros() as u64;
            let before = Instant::now();
            let units = encoder.encode(&ready, micros)?;
            let encoded = before.elapsed();
            (held, again) = (Some(ready), AGAIN);
            if units.is_empty() {
                continue;
            }
            meter.picture(captured, converted, encoded, units.iter().map(|(_, data)| data.len()).sum());
            deliver(&encoder, units, micros, output, pace)?;
            if !shown {
                shown = true;
                eprintln!("ecra: primeira imagem enviada ao fim de {:.2} s", start.elapsed().as_secs_f32());
            }
            break;
        }
        if sent.send(()).is_err() {
            break;
        }
    }
    Ok(())
}

fn deliver(encoder: &Encoder, units: Vec<(bool, Vec<u8>)>, micros: u64, output: &Output, pace: &Pace) -> Result<()> {
    for (key, mut data) in units {
        if key && !has_parameters(&data) {
            data.splice(0..0, encoder.header());
        }
        pace.handed();
        output.send(Media::Video { key, micros, data: Arc::new(data) }).map_err(|_| anyhow!("já ninguém vê"))?;
    }
    Ok(())
}

fn has_parameters(data: &[u8]) -> bool {
    data.windows(4).take(64).any(|at| at[..3] == [0, 0, 1] && at[3] & 31 == 7)
}
