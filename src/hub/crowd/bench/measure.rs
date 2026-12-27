//! O que se mede e como se mostra.
use std::time::{Duration, Instant};

use tokio::net::TcpStream;
pub fn report(label: &str, mut took: Vec<f64>) {
    took.sort_by(f64::total_cmp);
    let at = |part: f64| took.get(((took.len().max(1) - 1) as f64 * part) as usize).copied().unwrap_or(f64::NAN);
    println!("{label}: n={} mediana {:.1} ms, p95 {:.1} ms", took.len(), at(0.5), at(0.95));
}

/// O relógio que o GTK usa nos eventos.
pub fn clock() -> i64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec * 1_000_000 + now.tv_nsec / 1000
}

/// Quanto depois de cada instante apareceu na janela um evento destes, no sítio pedido.
pub fn arrivals(sent: &[(i64, u16, u16)], what: &str) -> Vec<f64> {
    let text = std::fs::read_to_string(std::env::var("BENCH_EVENTS").unwrap()).unwrap();
    let seen: Vec<(i64, f64, f64)> = text
        .lines()
        .map(|line| line.split(' ').collect::<Vec<_>>())
        .filter(|parts| parts.get(1) == Some(&what))
        .map(|parts| (parts[0].parse().unwrap(), parts[2].parse().unwrap(), parts[3].parse().unwrap()))
        .collect();
    let near = |value: f64, share: u16, size: f64| (value - f64::from(share) / 65535.0 * size).abs() < 3.0;
    sent.iter()
        .filter_map(|&(at, x, y)| {
            seen.iter().find(|one| one.0 >= at && one.0 < at + 900_000 && near(one.1, x, 1920.0) && near(one.2, y, 1080.0)).map(|one| (one.0 - at) as f64 / 1e3)
        })
        .collect()
}

pub fn cpu() -> f64 {
    let mut ticks = 0;
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        let Some((name, rest)) = stat.rsplit_once(')') else { continue };
        if name.contains("(gst-launch") || name.contains("(agent") {
            ticks += rest.split_whitespace().skip(11).take(2).map(|n| n.parse::<u64>().unwrap()).sum::<u64>();
        }
    }
    ticks as f64 / 100.0
}

pub fn captures() -> usize {
    let named = |entry: std::fs::DirEntry| std::fs::read_to_string(entry.path().join("comm")).is_ok_and(|name| name.starts_with("gst-launch"));
    std::fs::read_dir("/proc").unwrap().flatten().filter_map(|entry| named(entry).then_some(())).count()
}

/// O agente demora a abrir a porta.
pub async fn connect() -> TcpStream {
    let start = Instant::now();
    loop {
        match TcpStream::connect(("127.0.0.1", 8533)).await {
            Ok(stream) => break stream,
            Err(_) if start.elapsed() < Duration::from_secs(20) => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(problem) => panic!("o agente não abriu a porta: {problem}"),
        }
    }
}
