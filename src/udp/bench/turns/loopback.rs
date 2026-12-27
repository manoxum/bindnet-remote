//! O que custa o programa: sockets verdadeiros neste computador, sem rede pelo meio.
//! `cargo test --release udp::bench::loopback -- --ignored --nocapture`.
use std::time::{Duration, Instant};

use tokio::time::sleep;

use crate::link::Session;
use crate::udp::tests::{pair, until};
use crate::wire::frames::{self, MOTION, VIDEO};

/// 20 Mbit/s a 60 por segundo.
const PICTURE: usize = 41_667;
const LASTS: Duration = Duration::from_secs(10);

/// Tempo de processador gasto por este programa, em milissegundos.
#[cfg(unix)]
fn spent() -> f64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    let ms = |time: libc::timeval| time.tv_sec as f64 * 1000.0 + time.tv_usec as f64 / 1000.0;
    ms(usage.ru_utime) + ms(usage.ru_stime)
}

#[cfg(not(unix))]
fn spent() -> f64 {
    f64::NAN
}

fn quantiles(mut list: Vec<f64>) -> String {
    list.sort_by(f64::total_cmp);
    let at = |q: f64| list[((list.len() - 1) as f64 * q) as usize];
    format!("{:.0} {:.0} {:.0}", at(0.5), at(0.95), at(1.0))
}

#[tokio::test]
#[ignore = "bancada manual: imprime tempos"]
async fn loopback() {
    for (variant, knows) in [("tcp", false), ("udp", true), ("udp+fio", true)] {
        // Como no programa: a biblioteca QUIC num fio só dela.
        if variant.ends_with("fio") {
            bindnet_p2p::home::start();
        }
        let [(viewer, seen, _), (computer, felt, _)] = pair(knows).await;
        until(|| [&viewer, &computer].iter().all(|links| links.of(Session::Control).is_some_and(|link| link.udp == knows))).await;
        sleep(Duration::from_millis(500)).await;
        let (start, before) = (Instant::now(), spent());
        let micros = || start.elapsed().as_micros() as u64;
        let (mut late, mut moved, mut n) = (vec![], vec![], 0u64);
        let mut next = tokio::time::Instant::now();
        while start.elapsed() < LASTS {
            if n.is_multiple_of(8) {
                let data = frames::video(n == 0, micros(), &vec![7; PICTURE]);
                assert!(computer.of(Session::Control).unwrap().send_media(VIDEO, data, 1 << 20));
            }
            if n.is_multiple_of(4) {
                viewer.send(MOTION, frames::motion(micros() as f32 / 1000.0, 1.0));
            }
            n += 1;
            next += Duration::from_micros(2083);
            // O que chega vê-se logo que o fio volta a estar livre.
            while tokio::time::Instant::now() < next {
                let now = micros();
                for (_, (kind, data)) in seen.0.lock().unwrap().drain(..) {
                    if kind == VIDEO {
                        late.push((now - u64::from_be_bytes(data[1..9].try_into().unwrap())) as f64);
                    }
                }
                for (_, (kind, data)) in felt.0.lock().unwrap().drain(..) {
                    if kind == MOTION {
                        moved.push(now as f64 - f64::from(frames::read_motion(&data).unwrap().0) * 1000.0);
                    }
                }
                sleep(Duration::from_micros(1)).await;
            }
        }
        let cpu = 100.0 * (spent() - before) / start.elapsed().as_secs_f64() / 1000.0;
        println!(
            "BENCH|neste computador|{variant}|imagem µs {} | rato µs {} | {} imagens | processador {cpu:.1} %",
            quantiles(late.clone()),
            quantiles(moved),
            late.len()
        );
        viewer.close();
        computer.close();
    }
}
