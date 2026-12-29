//! O que cada imagem custa, escrito no registo de 5 em 5 segundos: sem isto não se sabe se uma
//! afinação melhorou ou piorou.
use std::time::{Duration, Instant};

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

const EVERY: Duration = Duration::from_secs(5);

pub struct Meter {
    since: Instant,
    /// Da captura até sair, da conversão e da codificação, em microssegundos.
    age: Vec<u64>,
    convert: Vec<u64>,
    encode: Vec<u64>,
    bytes: usize,
}

/// O relógio em que o sistema carimba as capturas, em décimos de microssegundo.
fn now() -> i64 {
    let (mut counter, mut frequency) = (0, 0);
    // SAFETY: dois ponteiros de saída locais; não falham desde o Windows XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut counter);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (i128::from(counter) * 10_000_000 / i128::from(frequency.max(1))) as i64
}

impl Meter {
    pub fn new() -> Meter {
        Meter { since: Instant::now(), age: Vec::new(), convert: Vec::new(), encode: Vec::new(), bytes: 0 }
    }

    /// Uma imagem pronta a sair; `captured` é o carimbo da captura.
    pub fn picture(&mut self, captured: i64, convert: Duration, encode: Duration, bytes: usize) {
        self.age.push((now() - captured).max(0) as u64 / 10);
        self.convert.push(convert.as_micros() as u64);
        self.encode.push(encode.as_micros() as u64);
        self.bytes += bytes;
        let passed = self.since.elapsed();
        if passed < EVERY {
            return;
        }
        let seconds = passed.as_secs_f64();
        eprintln!(
            "ecra: {:.0} img/s, {:.0} kbit/s; ms (meio / 95%): atraso {}, conversão {}, codificação {}",
            self.age.len() as f64 / seconds,
            self.bytes as f64 * 8.0 / 1000.0 / seconds,
            spread(&mut self.age),
            spread(&mut self.convert),
            spread(&mut self.encode),
        );
        *self = Meter::new();
    }
}

fn spread(values: &mut [u64]) -> String {
    values.sort_unstable();
    let at = |part: usize| values.get((values.len().saturating_sub(1)) * part / 100).map_or(0.0, |&v| v as f64 / 1000.0);
    format!("{:.1} / {:.1}", at(50), at(95))
}
