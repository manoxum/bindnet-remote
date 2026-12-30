//! Bancada: o mesmo ecrã, som e rato por TCP e por UDP, em redes más e em tempo simulado.
//! `cargo test --release udp::bench::networks -- --ignored --nocapture`; ver `compare.py`.
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::time::{Instant, sleep};

use air::{Air, Net};
use road::{Ends, Heard};
use score::Score;

use crate::link::{Session, Set};
use crate::wire::frames::{self, AUDIO, KEY, MOTION, VIDEO};

mod air;
mod capture;
mod folder;
mod road;
mod score;
mod services;
mod turns;

const LASTS: Duration = Duration::from_secs(60);
const VARIANTS: [&str; 4] = ["tcp", "tcp+ritmo", "tcp+ritmo+bbr", "udp"];

fn seed() -> u64 {
    std::env::var("BENCH_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(7)
}

async fn scenario(name: &str, variant: &str, net: Net) {
    let start = Instant::now();
    let (computer, viewer, score) = (Set::new(true), Set::new(false), Arc::new(Score::new(start)));
    let (seen, felt) = (score.clone(), score.clone());
    let watch: Heard = Arc::new(move |kind, data| match kind {
        VIDEO => seen.picture(&data),
        AUDIO => seen.heard(f64::from_be_bytes(data[8..16].try_into().unwrap())),
        _ => {}
    });
    let feel: Heard = Arc::new(move |kind, data| match kind {
        // Movimentos juntos: a soma dos instantes e quantos eram.
        MOTION => {
            let (sum, count) = frames::read_motion(&data).unwrap();
            felt.moved(felt.now() - f64::from(sum) / f64::from(count));
        }
        // O instante, em décimas de milissegundo, vai no código da tecla.
        KEY => {
            let (code, down) = frames::read_code(&data).unwrap();
            if down {
                let now = felt.now() * 10.0;
                felt.clicked((now - f64::from(code)).rem_euclid(65536.0) / 10.0);
            }
        }
        _ => {}
    });
    let air = |at| Air::new(net, seed() * 1000 + at);
    // Quem mostra ouve gestos; quem vê, imagem e som.
    let ends = Arc::new(Ends { near: (computer.clone(), feel), far: (viewer.clone(), watch), fallen: Default::default() });
    let udp = variant.starts_with("udp");
    let (there, back) = (air(1), air(2));
    let _roads = road::build(there.clone(), back.clone(), ends.clone(), udp, variant.ends_with("bbr"));
    while [&computer, &viewer].iter().any(|links| links.of(Session::Control).is_none_or(|link| link.udp != udp)) {
        sleep(Duration::from_millis(100)).await;
    }
    computer.watch(!services::quiet());
    let show = match variant {
        _ if services::quiet() => tokio::spawn(async {}),
        "tcp" => tokio::spawn(capture::before(start, computer.clone())),
        _ => tokio::spawn(capture::paced(start, computer.clone())),
    };
    let load = services::start(&there, &back, &computer, &viewer).await;
    sleep(Duration::from_secs(10)).await; // para a qualidade assentar; depois conta-se
    score.from.store(score.now() as u64, Ordering::Relaxed);
    let sounds = tokio::spawn(speak(computer.clone(), score.clone()));
    let clicks = hand(&viewer, &score).await;
    sounds.abort();
    show.abort();
    if let Some(load) = load {
        println!("SERVICO|{:.2} Mbit/s", load.bytes.load(Ordering::Relaxed) as f64 * 8.0 / 1e6 / (LASTS.as_secs_f64() + 11.0));
    }
    let sounds = (LASTS.as_millis() / 5) as usize;
    score.tell(name, variant, (clicks, sounds), LASTS, ends.fallen.load(Ordering::Relaxed));
}

/// Som de 5 em 5 ms, 80 bytes.
async fn speak(links: Arc<Set>, score: Arc<Score>) {
    let mut next = Instant::now();
    loop {
        let sound = [&[0; 8][..], &score.now().to_be_bytes(), &[0; 72]].concat();
        if let Some(link) = links.of(Session::Control) {
            score.udp.fetch_add(link.udp.into(), Ordering::Relaxed);
            link.send_media(AUDIO, sound, 256 << 10);
        }
        next += Duration::from_millis(5);
        tokio::time::sleep_until(next).await;
    }
}

/// Um segundo e meio de rato a 125 por segundo, uma pausa, três toques soltos; e outra vez.
async fn hand(links: &Set, score: &Score) -> usize {
    let (began, mut clicks) = (Instant::now(), 0);
    while began.elapsed() < LASTS && !services::quiet() {
        for _ in 0..188 {
            links.send(MOTION, frames::motion(score.now() as f32, 1.0));
            sleep(Duration::from_millis(8)).await;
        }
        for _ in 0..3 {
            sleep(Duration::from_millis(400)).await;
            let code = (score.now() * 10.0).rem_euclid(65536.0) as u16;
            links.send(KEY, frames::code(code, true));
            clicks += 1;
            sleep(Duration::from_millis(100)).await;
            links.send(KEY, frames::code(code, false));
        }
    }
    sleep((LASTS + Duration::from_secs(1)).saturating_sub(began.elapsed())).await;
    clicks
}

fn networks_to_try() -> Vec<(&'static str, Net)> {
    let net = |mbps: f64, one_way_ms, loss, burst, jitter_ms| Net { kbps: mbps * 1000.0, one_way_ms, loss, burst, jitter_ms, stall_ms: 0.0 };
    let nets = [
        ("limpa: 100 Mbit/s, 4 ms", net(100.0, 2.0, 0.0, 1.0, 0.0)),
        ("perda 1 %: 60 Mbit/s, 6 ms", net(60.0, 3.0, 1.0, 1.0, 1.0)),
        ("perda 5 %: 40 Mbit/s, 10 ms", net(40.0, 5.0, 5.0, 1.0, 1.0)),
        ("perda 5 % em rajadas de 4: 40 Mbit/s, 10 ms", net(40.0, 5.0, 5.0, 4.0, 1.0)),
        ("perda 15 %: 30 Mbit/s, 20 ms", net(30.0, 10.0, 15.0, 1.0, 2.0)),
        ("perda 5 %: 20 Mbit/s, 130 ms", net(20.0, 65.0, 5.0, 1.0, 2.0)),
        ("internet sem perdas: 40 Mbit/s, 160 ms", net(40.0, 80.0, 0.0, 1.0, 1.0)),
        ("internet com 1 %: 40 Mbit/s, 160 ms", net(40.0, 80.0, 1.0, 1.0, 1.0)),
        ("internet com 3 %: 40 Mbit/s, 160 ms", net(40.0, 80.0, 3.0, 1.0, 1.0)),
        ("variação de 30 ms: 60 Mbit/s, 10 ms", net(60.0, 5.0, 0.0, 1.0, 30.0)),
        ("má ligação 10 %: 20 Mbit/s, 140 ms", net(20.0, 70.0, 10.0, 1.0, 5.0)),
        ("má ligação 20 %: 20 Mbit/s, 140 ms", net(20.0, 70.0, 20.0, 1.0, 5.0)),
        ("má ligação 20 % em rajadas de 3: 20 Mbit/s, 140 ms", net(20.0, 70.0, 20.0, 3.0, 5.0)),
        ("estreita: 6 Mbit/s, 20 ms", net(6.0, 10.0, 0.0, 1.0, 1.0)),
        ("estreita: 2 Mbit/s, 40 ms, 1 %", net(2.0, 20.0, 1.0, 1.0, 1.0)),
    ];
    nets.into_iter().chain(air::phones()).collect()
}

#[tokio::test(start_paused = true)]
#[ignore = "bancada manual: imprime tempos"]
async fn networks() {
    let only = |name: &str, text: &str| std::env::var(name).map_or(true, |wanted| wanted.split(',').any(|wanted| text.contains(wanted)));
    for (name, net) in networks_to_try() {
        for variant in VARIANTS.into_iter().filter(|variant| std::env::var("BENCH_VARIANT").map_or(true, |v| v.split(',').any(|v| v == *variant))) {
            if only("BENCH_NET", name) {
                scenario(name, variant, net).await;
            }
        }
    }
}
