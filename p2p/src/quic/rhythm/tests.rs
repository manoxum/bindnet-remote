//! Uma rede de papel: um router com fila à frente de um percurso, ao pacote e sem relógio.
use std::collections::VecDeque;
use std::time::Duration;

use super::*;

const MTU: u64 = 1200;

struct Path {
    mbps: f64,
    /// Ida e volta com a rede vazia.
    rtt: Duration,
    /// Cada quantos pacotes se perde um.
    drops: Option<u64>,
    /// Demora a mais em cada confirmação, ao acaso até isto.
    jitter: Duration,
    /// Fila de outro aparelho, a partir deste instante.
    other: Option<(Duration, Duration)>,
}

const FREE: Path = Path { mbps: 40.0, rtt: Duration::from_millis(20), drops: None, jitter: Duration::ZERO, other: None };

struct Seen {
    /// O que passou, em Mbit/s, e a fila que cada pacote encontrou no router, por ordem.
    mbps: f64,
    queues: Vec<Duration>,
}

impl Seen {
    fn p95(&mut self) -> Duration {
        self.queues.sort();
        self.queues[self.queues.len() * 95 / 100]
    }
}

/// Vinte segundos; conta-se só a segunda metade.
fn drive(path: Path) -> Seen {
    let (start, step) = (Instant::now(), Duration::from_micros(100));
    let (mut light, mut flying, mut in_flight) = (Light::new(start, MTU as u16), VecDeque::<(Instant, Instant, bool)>::new(), 0);
    let (mut free, mut usual, mut tokens) = (start, path.rtt, 10.0 * MTU as f64);
    let (mut number, mut dice, mut passed, mut queues, mut last) = (0u64, 7u64, 0u64, vec![], start);
    for tick in 0..200_000u32 {
        let (now, half) = (start + step * tick, tick >= 100_000);
        while flying.front().is_some_and(|(at, ..)| *at <= now) {
            let (_, sent, lost) = flying.pop_front().unwrap();
            in_flight -= MTU;
            if lost {
                light.on_congestion_event(now, sent, false, MTU);
                continue;
            }
            usual = (usual * 7 + (now - sent)) / 8;
            passed += if half { MTU } else { 0 };
            light.acked(now, sent, MTU, usual);
            light.ended(now, in_flight);
        }
        // O compasso da biblioteca: uma janela e um quarto por ida e volta.
        tokens = (tokens + light.window() as f64 * 1.25 * step.as_secs_f64() / usual.as_secs_f64()).min(10.0 * MTU as f64);
        while tokens >= MTU as f64 && in_flight + MTU < light.window() {
            (number, tokens, in_flight) = (number + 1, tokens - MTU as f64, in_flight + MTU);
            let other = path.other.filter(|(from, _)| now - start >= *from).map_or(Duration::ZERO, |(_, queue)| queue);
            let queue = free.saturating_duration_since(now) + other;
            if half {
                queues.push(queue);
            }
            free = free.max(now) + Duration::from_secs_f64(MTU as f64 * 8.0 / 1e6 / path.mbps);
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            last = last.max(free + other + path.rtt + path.jitter.mul_f64((dice >> 40) as f64 / (1u64 << 24) as f64));
            flying.push_back((last, now, path.drops.is_some_and(|every| number.is_multiple_of(every))));
        }
    }
    Seen { mbps: passed as f64 * 8.0 / 1e6 / 10.0, queues }
}

#[test]
fn a_full_network_keeps_a_short_queue() {
    for (mbps, ms) in [(6.0, 20), (40.0, 20), (40.0, 160), (100.0, 4)] {
        let mut seen = drive(Path { mbps, rtt: Duration::from_millis(ms), ..FREE });
        let queue = seen.p95();
        println!("{mbps} Mbit/s, {ms} ms: passam {:.1}, fila p95 {queue:?}", seen.mbps);
        assert!(seen.mbps > mbps * 0.8, "{mbps} {ms}: só passam {}", seen.mbps);
        assert!(seen.p95() < Duration::from_millis(8), "{mbps} {ms}: fila de {:?}", seen.p95());
    }
}

#[test]
fn losses_and_jitter_do_not_choke_it() {
    let lossy = drive(Path { drops: Some(20), ..FREE });
    assert!(lossy.mbps > 25.0, "com 5 % de perdas: {}", lossy.mbps);
    let bad = drive(Path { drops: Some(4), ..FREE });
    assert!(bad.mbps > 25.0, "com 25 % de perdas: {}", bad.mbps);
    let shaky = drive(Path { jitter: Duration::from_millis(9), ..FREE });
    assert!(shaky.mbps > 20.0, "com variação: {}", shaky.mbps);
}

#[test]
fn a_queue_made_by_someone_else_does_not_starve_it() {
    let seen = drive(Path { other: Some((Duration::from_secs(5), Duration::from_millis(60))), ..FREE });
    assert!(seen.mbps > 20.0, "ficou com {}", seen.mbps);
}
