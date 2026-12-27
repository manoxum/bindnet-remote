//! Bancada de várias pessoas num agente a correr: quanto demora um gesto a chegar ao programa e à
//! imagem, e os cursores a chegar aos outros. Só para um ambiente isolado: mexe no rato dele.
//!
//! `BENCH_GUESTS=3 cargo test --release crowd_bench -- --ignored --nocapture`, com o agente a
//! aceitar os acordos de `secret(n)` e uma janela que escreva os eventos em `BENCH_EVENTS`.
mod measure;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use measure::{arrivals, captures, clock, connect, cpu, report};

use crate::net::listener::tune;
use crate::wire::conn::{self, Secret, Writer};
use crate::wire::frames::{BUTTON, CURSORS, HELLO, PING, POINTER, PONG, VIDEO, VIEW, code};

fn secret(guest: u8) -> Secret {
    Secret { id: [guest + 1; 16], key: [guest + 1; 32], issuer: true }
}

type Seen = Arc<Mutex<Vec<(Instant, u8, usize)>>>;

struct Guest(Arc<tokio::sync::Mutex<Writer>>, Seen);

impl Guest {
    async fn new(number: u8) -> Guest {
        let stream = connect().await;
        tune(&stream);
        let (mut reader, writer) = conn::dial(Box::new(stream), conn::NETWORK, &secret(number)).await.unwrap();
        let (writer, seen) = (Arc::new(tokio::sync::Mutex::new(writer)), Seen::default());
        let (back, log) = (writer.clone(), seen.clone());
        tokio::spawn(async move {
            while let Ok((kind, data)) = reader.read().await {
                log.lock().unwrap().push((Instant::now(), kind, data.len()));
                if kind == PING {
                    back.lock().await.write(PONG, &data).await.unwrap();
                }
            }
        });
        let guest = Guest(writer, seen);
        let cursors = std::env::var("BENCH_OLD").is_err();
        guest.send(HELLO, format!(r#"{{"name":"g{number}","os":"linux","cursors":{cursors}}}"#).as_bytes()).await;
        // O primeiro pedido abre a pergunta do sistema, que alguém tem de aceitar.
        while guest.last(VIDEO).is_none() {
            guest.send(VIEW, br#"{"width":1920,"height":1080,"fps":60,"audio":false}"#).await;
            for _ in 0..40 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                if guest.last(VIDEO).is_some() {
                    break;
                }
            }
        }
        guest
    }

    async fn send(&self, kind: u8, data: &[u8]) {
        self.0.lock().await.write(kind, data).await.unwrap();
    }

    async fn point(&self, x: u16, y: u16) {
        self.send(POINTER, &[x.to_be_bytes(), y.to_be_bytes()].concat()).await;
    }

    fn last(&self, kind: u8) -> Option<Instant> {
        self.1.lock().unwrap().iter().rev().find(|one| one.1 == kind).map(|one| one.0)
    }

    /// Com o ecrã parado, a próxima imagem é a do que se vai fazer.
    async fn quiet(&self) {
        while !self.last(VIDEO).is_some_and(|at| (90..250).contains(&at.elapsed().as_millis())) {
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
    }

    async fn after(&self, kind: u8, start: Instant) -> Option<f64> {
        while start.elapsed() < Duration::from_millis(400) {
            let found = self.1.lock().unwrap().iter().rev().take_while(|one| one.0 > start).filter(|one| one.1 == kind).last().map(|one| one.0);
            if let Some(at) = found {
                return Some((at - start).as_secs_f64() * 1e3);
            }
            tokio::time::sleep(Duration::from_micros(200)).await;
        }
        None
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "bancada manual: precisa de um agente e de um ecrã isolado"]
async fn crowd_bench() {
    let count: u8 = std::env::var("BENCH_GUESTS").unwrap().parse().unwrap();
    let mut guests = vec![];
    for number in 0..count {
        guests.push(Guest::new(number).await);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    let spot = |step: usize| ((8000 + step * 7919 % 48000) as u16, (12000 + step * 5417 % 40000) as u16);
    let (mut image, mut sent, mut drawn) = (vec![], vec![], vec![]);
    for step in 0..80 {
        let guest = &guests[step % guests.len()];
        guest.quiet().await;
        let ((x, y), start) = (spot(step), Instant::now());
        sent.push((clock(), x, y));
        guest.point(x, y).await;
        if count == 1 {
            image.extend(guest.after(VIDEO, start).await);
        } else {
            drawn.extend(guests[(step + 1) % guests.len()].after(CURSORS, start).await);
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
    let label = if count == 1 { "mover -> programa" } else { "mover -> programa (deve ser 0: so o cursor desenhado)" };
    report(label, arrivals(&sent, "motion"));
    report("mover -> cursor no ecra dos outros", drawn);
    let mut clicks = vec![];
    for step in 0..60 {
        let guest = &guests[step % guests.len()];
        tokio::time::sleep(Duration::from_millis(450)).await;
        guest.quiet().await;
        let ((x, y), start) = (spot(step + 100), Instant::now());
        clicks.push((clock(), x, y));
        guest.point(x, y).await;
        guest.send(BUTTON, &code(272, true)).await;
        guest.send(BUTTON, &code(272, false)).await;
        image.extend(guest.after(VIDEO, start).await);
    }
    report("clique -> programa, no sitio certo", arrivals(&clicks, "press"));
    report("gesto -> imagem", image);

    std::fs::write(std::env::var("BENCH_EVENTS").unwrap() + ".busy", "").unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    guests.iter().for_each(|guest| guest.1.lock().unwrap().clear());
    let (before, start) = (cpu(), Instant::now());
    tokio::time::sleep(Duration::from_secs(10)).await;
    let used = (cpu() - before) / start.elapsed().as_secs_f64() * 100.0;
    println!("em movimento: {} capturas, agente e codificadores {used:.0}% de um nucleo", captures());
    for guest in &guests {
        let seen = guest.1.lock().unwrap();
        let video: Vec<_> = seen.iter().filter(|one| one.1 == VIDEO).collect();
        let gaps = video.windows(2).map(|pair| (pair[1].0 - pair[0].0).as_secs_f64() * 1e3).collect();
        report(&format!("  {} imagens/s, {} kbit/s, intervalo", video.len() / 10, video.iter().map(|one| one.2).sum::<usize>() * 8 / 10_000), gaps);
    }
}
