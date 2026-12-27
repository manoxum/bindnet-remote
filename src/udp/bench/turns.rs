//! Ida e volta de uma moldura de controle, sem carga e com imagem, som e ficheiros a passar. Uma
//! linha por medida, para a bateria aprovar ou reprovar:
//! `LATENCIA|<meio>|<repouso ou carga>|<mediana> <p95> <p99> <máximo> <amostras>`, em milissegundos.
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

use super::road::AbortOnDrop;
use crate::link::{Link, Session, Set};
use crate::udp::Inbox;
use crate::wire::frames::{self, AUDIO, CHUNK, KEY, LEAVE, MOTION, VIDEO};

mod cost;
mod direct;
mod loopback;

/// Uma resposta que não chega neste tempo conta como tendo demorado isto.
const LOST: Duration = Duration::from_secs(1);
/// Quem pede carga ao outro lado carrega nesta tecla.
const LOAD: u16 = 1;

/// O que passa durante a carga, em Mbit/s.
#[derive(Clone, Copy)]
pub struct Load {
    pub picture: f64,
    pub files: f64,
}

/// Um lado: quem mede ouve as respostas; o outro devolve cada movimento e faz a carga.
pub struct End {
    links: OnceLock<Arc<Set>>,
    back: UnboundedSender<Instant>,
    orders: UnboundedSender<Option<bool>>,
    measures: bool,
}

impl Inbox for End {
    fn receive(&self, _: &Arc<Link>, kind: u8, data: Vec<u8>) {
        match kind {
            MOTION if self.measures => drop(self.back.send(Instant::now())),
            MOTION => drop(self.links.get().map(|links| links.send(MOTION, data))),
            KEY => drop(self.orders.send(frames::read_code(&data).map(|(_, down)| down))),
            LEAVE => drop(self.orders.send(None)),
            _ => {}
        }
    }

    fn closed(&self) {
        let _ = self.orders.send(None);
    }
}

pub struct Ears {
    back: UnboundedReceiver<Instant>,
    orders: UnboundedReceiver<Option<bool>>,
}

pub fn end(measures: bool) -> (Arc<End>, Ears) {
    let ((back, hear), (orders, ordered)) = (unbounded_channel(), unbounded_channel());
    (Arc::new(End { links: OnceLock::new(), back, orders, measures }), Ears { back: hear, orders: ordered })
}

impl End {
    pub fn on(&self, links: &Arc<Set>) {
        let _ = self.links.set(links.clone());
    }
}

/// O lado que responde, até o outro se despedir.
pub async fn answer(links: Arc<Set>, mut ears: Ears, load: Load) {
    let mut working = None;
    while let Some(Some(on)) = ears.orders.recv().await {
        working = on.then(|| AbortOnDrop(tokio::spawn(work(links.clone(), load)).abort_handle()));
    }
    drop(working);
}

/// Imagem a 60 por segundo, som de 5 em 5 ms e ficheiros, todos ao mesmo tempo.
async fn work(links: Arc<Set>, load: Load) {
    let ticks = |every| {
        let mut ticks = interval(every);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        ticks
    };
    let block = Duration::from_secs_f64((64 << 10) as f64 * 8.0 / 1e6 / load.files);
    let (mut pictures, mut sounds, mut files) = (ticks(Duration::from_micros(16_667)), ticks(Duration::from_millis(5)), ticks(block));
    let picture = vec![7; (load.picture * 1e6 / 8.0 / 60.0) as usize];
    let mut key = true;
    loop {
        tokio::select! {
            _ = pictures.tick() => {
                let Some(link) = links.of(Session::Control) else { continue };
                // Como no programa: com uma à espera, a seguinte nem se codifica.
                if timeout(Duration::ZERO, link.room()).await.is_ok() && link.send_media(VIDEO, frames::video(key, 0, &picture), 1 << 20) {
                    key = false;
                }
            }
            _ = sounds.tick() => {
                if let Some(link) = links.of(Session::Control) {
                    link.send_media(AUDIO, vec![5; 90], 256 << 10);
                }
            }
            _ = files.tick() => {
                if let Some(route) = links.spare(None).into_iter().next() {
                    route.link.send_bulk(CHUNK, vec![3; 64 << 10]);
                }
            }
        }
    }
}

async fn series(links: &Set, ears: &mut Ears, gap: Duration, lasts: Duration) -> Vec<f64> {
    let (start, mut took) = (Instant::now(), vec![]);
    while ears.back.try_recv().is_ok() {}
    while start.elapsed() < lasts {
        if !gap.is_zero() {
            sleep(gap).await;
        }
        let sent = Instant::now();
        links.send(MOTION, frames::motion(1.0, 1.0));
        let back = timeout(LOST, ears.back.recv()).await.ok().flatten();
        took.push(back.map_or(LOST, |at| at - sent).as_secs_f64() * 1000.0);
    }
    took
}

fn tell(medium: &str, state: &str, mut took: Vec<f64>) {
    took.sort_by(f64::total_cmp);
    let at = |part: f64| took[((took.len() - 1) as f64 * part) as usize];
    println!("LATENCIA|{medium}|{state}|{:.4} {:.4} {:.4} {:.4} {}", at(0.5), at(0.95), at(0.99), at(1.0), took.len());
}

/// O lado que mede. `names`: o nome de cada medida e a pausa entre movimentos.
pub async fn measure(links: Arc<Set>, mut ears: Ears, names: &[(&str, Duration)], lasts: Duration) {
    for (state, on) in [("repouso", false), ("carga", true)] {
        links.send(KEY, frames::code(LOAD, on));
        // O tempo de a imagem e a rede assentarem.
        sleep(Duration::from_secs(3)).await;
        for (medium, gap) in names {
            tell(medium, state, series(&links, &mut ears, *gap, lasts).await);
        }
    }
    links.send(LEAVE, vec![]);
    sleep(Duration::from_millis(300)).await;
    links.close();
}
