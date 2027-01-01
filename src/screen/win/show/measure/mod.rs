//! Quanto uma imagem demora desde o agente até ao monitor, na janela própria ou no navegador. Ocupa o ecrã
//! uns 12 segundos. Com `BINDNET_JANELA` = caminho do programa mede a janela; sem ele, o navegador:
//! `cargo test --release image_to_monitor -- --ignored --nocapture`.
use std::sync::mpsc::channel;
use std::time::Duration;

use tokio::sync::mpsc::unbounded_channel;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use screen::watch;
use source::{FLIP, encoded};

use super::{ADDRESS, ARGUMENT};
use crate::screen::viewer::{Event, Viewer, open_window, place};
use crate::screen::win::device::Runtime;
use crate::wire::frames::{VIDEO, VIEW_INFO};

mod compare;
mod decoder;
mod hand;
mod screen;
mod source;
mod touch;

/// De propósito fora do ritmo do monitor: a medida passa por todos os desfasamentos, e não só por um.
const PACE: Duration = Duration::from_micros(17_300);
const NAME: &str = "Medida";

fn now() -> i64 {
    let mut ticks = 0;
    // SAFETY: saída local.
    unsafe { QueryPerformanceCounter(&mut ticks).unwrap() };
    ticks
}

fn launch(address: &str) -> anyhow::Result<()> {
    let Ok(program) = std::env::var("BINDNET_JANELA") else { return open_window(address) };
    std::process::Command::new(program).arg(ARGUMENT).env(ADDRESS, address).spawn()?;
    Ok(())
}

#[tokio::test]
#[ignore = "ocupa o ecrã: mede da chegada da imagem ao monitor"]
async fn image_to_monitor() {
    let _runtime = Runtime::start().unwrap();
    let own = std::env::var_os("BINDNET_JANELA").is_some();
    let units = encoded(600);
    let (events, mut waiting) = unbounded_channel();
    let viewer = Viewer::start(events, launch).await.unwrap();
    let asked = now();
    if own {
        let monitor = crate::input::monitor_list().into_iter().find(|monitor| monitor.primary).unwrap().name;
        viewer.open_projected("nó", NAME, &monitor).unwrap();
    } else {
        viewer.open("nó", NAME, false).unwrap();
    }
    let Some(Event::Opened { screen: window, .. }) = waiting.recv().await else { panic!("a janela não abriu") };
    let opened = now();
    if !own {
        place(format!("{}{NAME}", crate::appwindow::protocol::VIEWER_MARK), "fullscreen");
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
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
    tokio::time::sleep(Duration::from_millis(500)).await;
    stop.send(()).unwrap();
    let seen = watcher.join().unwrap();
    window.send(VIEW_INFO, br#"{"width":0,"height":0,"close":true}"#);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut ticks = 0;
    // SAFETY: saída local.
    unsafe { QueryPerformanceFrequency(&mut ticks).unwrap() };
    let millis = |ticks_between: i64| ticks_between as f64 * 1000.0 / ticks as f64;
    // Os dois primeiros segundos são de arranque.
    let mut took: Vec<f64> = sent[6..]
        .iter()
        .filter_map(|(at, light)| seen.iter().find(|(shown, now)| now == light && shown > at).map(|(shown, _)| millis(shown - at)))
        .filter(|took| *took < 320.0)
        .collect();
    took.sort_by(f64::total_cmp);
    assert!(took.len() > 15, "só se viram {} mudanças no ecrã", took.len());
    let at = |part: usize| took[(took.len() - 1) * part / 100];
    let who = if own { "janela" } else { "navegador" };
    println!(
        "{who}: abriu em {:.0} ms; no monitor: metade até {:.1} ms, 95% até {:.1} ms, pior {:.1} ms ({} medidas)",
        millis(opened - asked),
        at(50),
        at(95),
        at(100),
        took.len()
    );
}
