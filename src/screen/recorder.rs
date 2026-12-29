use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::AsyncReadExt;
use tokio::time::{Instant, sleep, timeout};

use super::{Media, Output, cable, nal::Splitter};
use crate::phone::adb;
use crate::wire::messages::ViewRequest;

/// Débito em bit/s e lado maior, do melhor para o que qualquer aparelho aceita. Com outro vídeo aberto
/// (uma rede social basta), o codificador do celular recusa o tamanho, seja qual for o débito.
const LEVELS: [(&str, u32); 4] = [("12000000", 1920), ("8000000", 1920), ("8000000", 1600), ("6000000", 1280)];
/// Em movimento, a imagem seguinte marca o fim da anterior; só este silêncio a dá por inteira.
/// O USB pára a meio das grandes (medido: até 40 ms): menos do que isto cortava-as e o ecrã
/// enchia-se de blocos.
const QUIET: Duration = Duration::from_millis(70);
/// A gravação anterior ocupa o codificador do celular mais uns instantes, e a nova falha: insiste-se
/// depressa durante este tempo, e só depois se desce de nível.
const BUSY: Duration = Duration::from_secs(4);
/// Nos níveis seguintes já não há gravação anterior a acabar.
const REFUSED: Duration = Duration::from_millis(600);
const RETRY: Duration = Duration::from_millis(250);
const TURNED: Duration = Duration::from_secs(2);

/// Mostra o ecrã de um celular. O Android para ao fim de três minutos e não acompanha a
/// rotação: em ambos os casos recomeça-se.
pub async fn record(serial: String, request: ViewRequest, output: Output) {
    let started = Instant::now();
    // Com «:» o adb vai por Wi-Fi, que não aguenta o débito do cabo.
    let first = usize::from(serial.contains(':'));
    let mut level = first;
    let mut empty: Option<Instant> = None;
    let mut ours = true;
    while !output.is_closed() {
        let since = Instant::now();
        if ours {
            ours = matches!(cable::session(&serial, request, LEVELS[first].0, &output, started).await, Ok(true));
            if ours && since.elapsed() < Duration::from_secs(2) {
                sleep(Duration::from_secs(2)).await;
            }
            continue;
        }
        match session(&serial, request, LEVELS[level], &output, started).await {
            Ok(true) => empty = None,
            Ok(false) if empty.get_or_insert(since).elapsed() < if level == first { BUSY } else { REFUSED } => {
                sleep(RETRY).await;
                continue;
            }
            // Nem uma imagem, várias vezes: o codificador deste aparelho não quer este nível.
            Ok(false) if level + 1 < LEVELS.len() => {
                (level, empty) = (level + 1, None);
                continue;
            }
            Ok(false) => drop(output.send(Media::Problem("o celular não deixou gravar o ecrã; pode já haver outra gravação".into()))),
            Err(problem) => drop(output.send(Media::Problem(format!("{problem:#}")))),
        }
        if since.elapsed() < Duration::from_secs(2) {
            sleep(Duration::from_secs(2)).await;
        }
    }
}

/// `false` se acabou sem ter mostrado nada.
async fn session(serial: &str, request: ViewRequest, (rate, longest): (&str, u32), output: &Output, started: Instant) -> Result<bool> {
    let screen = adb::screen(serial).await?;
    let (width, height, turns) = screen;
    let (width, height) = if turns % 2 == 1 { (height, width) } else { (width, height) };
    let scale = f64::from(request.width.clamp(320, longest)) / f64::from(width.max(height));
    let fit = |side: u32| ((f64::from(side) * scale.min(1.0)) as u32) & !15;
    let size = format!("{}x{}", fit(width), fit(height));
    let _ = output.send(Media::Info { width: fit(width), height: fit(height) });
    let mut recorder = adb::on(serial, &["exec-out", "screenrecord", "--output-format=h264", "--bit-rate", rate, "--size", &size, "-"]).spawn()?;
    let mut video = recorder.stdout.take().context("sem saída")?;
    let (mut splitter, mut buffer) = (Splitter::default(), vec![0; 64 << 10]);
    let mut shown = false;
    // À parte: a pergunta demora mais de 100 ms, e parar de ler o vídeo esse tempo juntava as imagens todas.
    let turned = async {
        loop {
            sleep(TURNED).await;
            if adb::screen(serial).await? != screen {
                return anyhow::Ok(());
            }
        }
    };
    tokio::pin!(turned);
    loop {
        let pictures = tokio::select! {
            read = timeout(QUIET, video.read(&mut buffer)) => match read {
                Ok(Ok(0)) | Ok(Err(_)) => return Ok(shown),
                Ok(Ok(size)) => splitter.push(&buffer[..size]),
                Err(_) => match splitter.flush() {
                    Some(picture) => vec![picture],
                    None => {
                        // Ecrã parado: espera sem gastar processador.
                        let size = tokio::select! {
                            read = video.read(&mut buffer) => read?,
                            turn = &mut turned => return turn.map(|()| true),
                        };
                        if size == 0 { return Ok(shown) }
                        splitter.push(&buffer[..size])
                    }
                },
            },
            turn = &mut turned => return turn.map(|()| true),
        };
        for (key, data) in pictures {
            shown = true;
            output.send(Media::Video { key, micros: started.elapsed().as_micros() as u64, data: Arc::new(data) })?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Num celular a sério: `BINDNET_SERIAL=… cargo test the_phone_shows_its_screen -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn the_phone_shows_its_screen() {
        let (output, mut media) = tokio::sync::mpsc::unbounded_channel();
        let request = serde_json::from_str(r#"{"width":1920,"height":1080,"fps":60,"audio":false}"#).unwrap();
        let task = tokio::spawn(record(std::env::var("BINDNET_SERIAL").unwrap(), request, output));
        let (started, mut size) = (Instant::now(), (0, 0));
        loop {
            match timeout(Duration::from_secs(15), media.recv()).await.expect("sem imagem").unwrap() {
                Media::Info { width, height } => size = (width, height),
                Media::Video { .. } => break,
                Media::Problem(problem) => panic!("{problem}"),
                Media::Cursor(_) => {}
            }
        }
        eprintln!("primeira imagem em {} ms, {size:?}", started.elapsed().as_millis());
        task.abort();
    }
}
