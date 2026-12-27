//! Ensaios manuais, só num PipeWire à parte (`XDG_RUNTIME_DIR` próprio) e com sinal de teste.
//! Imprimem `pronto` e ficam vivos `TRIAL_SECONDS` segundos, para outro programa ler a fonte.
use std::time::Duration;

use tokio::time::{Instant, sleep, sleep_until};

use super::*;
use crate::phone::adb::command;
use crate::screen::gdp::{self, Parcel};

const VIDEO: &str = "videotestsrc is-live=true pattern=ball ! video/x-raw,width=1280,height=720,framerate=30/1 ! x264enc tune=zerolatency speed-preset=ultrafast \
     ! h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au ! gdppay ! fdsink fd=1";
/// Como o Android: 20 ms, um canal.
const SOUND: &str =
    "audiotestsrc is-live=true samplesperbuffer=960 freq=440 ! audio/x-raw,rate=48000,channels=1 ! opusenc bitrate=64000 frame-size=20 ! gdppay ! fdsink fd=1";

async fn trial(device: &str, source: &str) {
    let mut encoder = command("gst-launch-1.0").arg("-q").args(source.split_whitespace()).spawn().unwrap();
    let mut out = encoder.stdout.take().unwrap();
    let card = Card { device: device.into(), id: "trial".into(), name: "Ensaio".into() };
    let info = DeviceInfo { width: 1280, height: 720, fps: 30, ..DeviceInfo::default() };
    let mut running = Running::start(&card, &info).await.unwrap();
    println!("pronto {}", running.method());
    let seconds = std::env::var("TRIAL_SECONDS").ok().and_then(|text| text.parse().ok()).unwrap_or(8);
    let (end, mut turned) = (Instant::now() + Duration::from_secs(seconds), 0);
    let mut pushed = 0u32;
    while Instant::now() < end {
        if let Parcel::Unit(unit) = gdp::read(&mut out).await.unwrap() {
            // A meio, o celular fica de pé.
            turned = if pushed > 90 { 1 } else { turned };
            running.push(&Piece { seq: pushed, micros: unit.micros, key: unit.key, turns: turned, data: &unit.data }).await.unwrap();
            pushed += 1;
        }
    }
    assert!(pushed > 100, "{pushed}");
    drop(running);
    sleep_until(end + Duration::from_millis(500)).await;
    println!("largado");
    sleep(Duration::from_secs(1)).await;
}

#[tokio::test]
#[ignore = "ensaio manual: precisa de um PipeWire à parte"]
async fn camera_trial() {
    trial(CAMERA, VIDEO).await;
}

#[tokio::test]
#[ignore = "ensaio manual: precisa de um PipeWire à parte"]
async fn microphone_trial() {
    trial(MICROPHONE, SOUND).await;
}
