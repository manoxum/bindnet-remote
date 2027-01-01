//! Várias versões da janela em blocos curtos e alternados, com ou sem um aviso à vista. Cada bloco ocupa o ecrã uns
//! 15 s: `BINDNET_BLOCOS=4 BINDNET_JANELAS="antes,limpa,<exe>;depois,aviso,<exe>" cargo test --release which_is_quicker -- --ignored --nocapture`.
use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::time::Duration;

use tokio::sync::mpsc::unbounded_channel;
use windows::Win32::System::Performance::QueryPerformanceFrequency;

use super::screen::watch;
use super::source::{FLIP, encoded};
use super::{ADDRESS, ARGUMENT, NAME, PACE, now};
use crate::screen::viewer::{Event, Viewer};
use crate::screen::win::device::Runtime;
use crate::wire::frames::{VIDEO, VIEW_INFO};

/// As primeiras mudanças são de arranque.
const WARM: usize = 8;
/// Menos do que o tempo entre duas mudanças: senão contava-se a seguinte.
const MOST: f64 = 110.0;

static PROGRAM: Mutex<String> = Mutex::new(String::new());

fn launch(address: &str) -> anyhow::Result<()> {
    std::process::Command::new(&*PROGRAM.lock().unwrap()).arg(ARGUMENT).env(ADDRESS, address).spawn()?;
    Ok(())
}

/// Metade, 95 % e quantas, em milésimos.
async fn block(units: &[Vec<u8>], program: &str, dock: bool) -> (f64, f64, usize) {
    *PROGRAM.lock().unwrap() = program.into();
    let (events, mut waiting) = unbounded_channel();
    let viewer = Viewer::start(events, launch).await.unwrap();
    let monitor = crate::input::monitor_list().into_iter().find(|monitor| monitor.primary).unwrap().name;
    viewer.open_projected("nó", NAME, &monitor).unwrap();
    let Some(Event::Opened { screen: window, .. }) = waiting.recv().await else { panic!("a janela não abriu") };
    if dock {
        window.send(VIEW_INFO, r#"{"width":0,"height":0,"error":"Medida com a doca aberta."}"#.as_bytes());
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (stop, stopped) = channel();
    let watcher = std::thread::spawn(move || watch(stopped));
    let mut pace = tokio::time::interval(PACE);
    let mut sent = Vec::new();
    for (number, unit) in units.iter().enumerate() {
        pace.tick().await;
        if (number as u64).is_multiple_of(FLIP) {
            sent.push((now(), number as u64 / FLIP % 2 == 1));
        }
        window.send(VIDEO, unit);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    stop.send(()).unwrap();
    let seen = watcher.join().unwrap();
    window.send(VIEW_INFO, br#"{"width":0,"height":0,"close":true}"#);
    tokio::time::sleep(Duration::from_millis(400)).await;
    let mut ticks = 0;
    // SAFETY: saída local.
    unsafe { QueryPerformanceFrequency(&mut ticks).unwrap() };
    let mut took: Vec<f64> = sent[WARM..]
        .iter()
        .filter_map(|(at, light)| seen.iter().find(|(shown, now)| now == light && shown > at).map(|(shown, _)| (shown - at) as f64 * 1000.0 / ticks as f64))
        .filter(|took| *took < MOST)
        .collect();
    took.sort_by(f64::total_cmp);
    assert!(took.len() > 60, "só se viram {} mudanças", took.len());
    (took[took.len() / 2], took[took.len() * 95 / 100], took.len())
}

#[tokio::test]
#[ignore = "ocupa o ecrã: compara versões da janela"]
async fn which_is_quicker() {
    let _runtime = Runtime::start().unwrap();
    // Cada uma: nome, com ou sem aviso à vista, e o programa.
    let all = std::env::var("BINDNET_JANELAS").unwrap();
    let all: Vec<Vec<&str>> = all.split(';').map(|one| one.splitn(3, ',').collect()).collect();
    let blocks: usize = std::env::var("BINDNET_BLOCOS").unwrap().parse().unwrap();
    let units = encoded((100 + WARM as u64) * FLIP);
    let began = std::time::Instant::now();
    for turn in 0..blocks {
        // A ordem inverte-se: o que aquece ou arrefece pelo meio não cai sempre no mesmo.
        for at in 0..all.len() {
            let one = &all[if turn % 2 == 0 { at } else { all.len() - 1 - at }];
            let (half, most, count) = block(&units, one[2], one[1] == "aviso").await;
            println!("bloco {turn} {}: metade {half:.2} ms, 95% {most:.2} ms ({count})", one[0]);
        }
    }
    println!("no ecrã {} s", began.elapsed().as_secs());
}
