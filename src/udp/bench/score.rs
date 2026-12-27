//! O que cada lado viu e sentiu.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::time::Instant;

pub struct Score {
    start: Instant,
    pub from: AtomicU64,
    /// Sons que saíram com o controle em UDP.
    pub udp: AtomicUsize,
    picture: Mutex<Picture>,
    moves: Mutex<Vec<f64>>,
    clicks: Mutex<Vec<f64>>,
    sound: Mutex<Vec<f64>>,
}

#[derive(Default)]
struct Picture {
    late: Vec<f64>,
    /// Quando chegou cada uma e de quando era.
    seen: Vec<(f64, f64)>,
    last: Option<u32>,
    bytes: usize,
    rates: f64,
    broken: usize,
}

fn quantile(list: &mut [f64], at: f64) -> f64 {
    list.sort_by(f64::total_cmp);
    list.get(((list.len().max(1) - 1) as f64 * at) as usize).copied().unwrap_or(f64::NAN)
}

impl Score {
    pub fn new(start: Instant) -> Score {
        Score {
            start,
            from: AtomicU64::new(u64::MAX),
            udp: AtomicUsize::new(0),
            picture: Mutex::default(),
            moves: Mutex::default(),
            clicks: Mutex::default(),
            sound: Mutex::default(),
        }
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    fn counts(&self) -> bool {
        self.now() >= self.from.load(Ordering::Relaxed) as f64
    }

    /// Uma imagem chegou; sem as anteriores desde a última completa não se vê.
    pub fn picture(&self, data: &[u8]) {
        let short = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
        let (key, sent) = (data[0] == 1, u64::from_be_bytes(data[1..9].try_into().unwrap()) as f64 / 1000.0);
        let (number, rate, now, mut picture) = (short(9), short(13), self.now(), self.picture.lock().unwrap());
        if !key && picture.last != number.checked_sub(1) {
            picture.broken += 1;
            return;
        }
        picture.last = Some(number);
        if self.counts() {
            picture.late.push(now - sent);
            picture.seen.push((now, sent));
            picture.bytes += data.len();
            picture.rates += f64::from(rate);
        }
    }

    pub fn moved(&self, late: f64) {
        self.moves.lock().unwrap().push(late);
    }

    pub fn clicked(&self, late: f64) {
        self.clicks.lock().unwrap().push(late);
    }

    pub fn heard(&self, sent: f64) {
        if self.counts() {
            self.sound.lock().unwrap().push(self.now() - sent);
        }
    }

    /// Uma linha: nome da variante e números separados por espaços, para `compare.py`.
    pub fn tell(&self, name: &str, variant: &str, sent: (usize, usize), lasted: Duration, fallen: usize) {
        let (mut picture, seconds) = (self.picture.lock().unwrap(), lasted.as_secs_f64());
        // Idade do que está à vista, de 5 em 5 ms: conta também as paragens.
        let (mut ages, mut at, end) = (vec![], self.from.load(Ordering::Relaxed) as f64, self.now());
        let mut shown = picture.seen.iter().peekable();
        let mut current = at;
        while at < end {
            while let Some((_, sent)) = shown.next_if(|(when, _)| *when <= at) {
                current = *sent;
            }
            ages.push(at - current);
            at += 5.0;
        }
        let count = picture.late.len() as f64;
        let mut row = vec![count / seconds, picture.bytes as f64 * 8.0 / 1e6 / seconds, picture.rates / count / 1000.0];
        row.extend([0.5, 0.95, 1.0].map(|q| quantile(&mut picture.late, q)));
        row.extend([0.5, 0.95, 1.0].map(|q| quantile(&mut ages, q)));
        for (list, sent) in [(&self.moves, None), (&self.clicks, Some(sent.0)), (&self.sound, Some(sent.1))] {
            let mut list = list.lock().unwrap();
            let missing = sent.map_or(0.0, |sent| 100.0 * (1.0 - list.len() as f64 / sent.max(1) as f64));
            row.extend([0.5, 0.95, 1.0].map(|q| quantile(&mut list, q)));
            row.push(missing);
        }
        row.extend([picture.broken as f64, fallen as f64, 100.0 * self.udp.load(Ordering::Relaxed) as f64 / sent.1 as f64]);
        println!("BENCH|{name}|{variant}|{}", row.iter().map(|value| format!("{value:.2}")).collect::<Vec<_>>().join(" "));
    }
}
