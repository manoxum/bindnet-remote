//! As contas do ensaio: tempos, cores, quadrados que mudam, processador e memória.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use super::super::super::report::line;
use super::super::super::window::{self, Window};
use crate::pixels;

/// A imagem anterior, com a largura e a altura.
pub type Previous = (Vec<u8>, i32, i32);

pub struct Tally {
    started: Instant,
    processor: Duration,
    times: Vec<Duration>,
    uniform: usize,
    tiles: BTreeMap<(usize, usize), usize>,
}

/// Tempo de processador gasto por este processo.
fn processor() -> Duration {
    let none = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut born, mut ended, mut kernel, mut user) = (none, none, none, none);
    // SAFETY: estruturas nossas; o processo é este.
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, &mut ended, &mut kernel, &mut user) } == 0 {
        return Duration::ZERO;
    }
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// O máximo de memória residente, em KiB.
fn memory() -> usize {
    // SAFETY: a estrutura é nossa e o tamanho declarado é o dela.
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) == 0 { 0 } else { counters.PeakWorkingSetSize / 1024 }
    }
}

impl Tally {
    pub fn new() -> Self {
        Self { started: Instant::now(), processor: processor(), times: Vec::new(), uniform: 0, tiles: BTreeMap::new() }
    }

    pub fn add(&mut self, image: &[u8], window: &Window, took: Duration, previous: Option<&Previous>) {
        self.times.push(took);
        let number = self.times.len();
        if let Some(colour) = pixels::single_colour(image) {
            self.uniform += 1;
            let what = if colour == [0; 3] { "toda preta".into() } else { format!("de uma só cor (BGR {colour:?})") };
            line(&format!("imagem {number}: {what}"));
        }
        match previous {
            Some((before, width, height)) if (*width, *height) == (window.width, window.height) => {
                let changed = pixels::changed(before, image, *width as usize, *height as usize);
                if !changed.is_empty() {
                    line(&format!("imagem {number}: mudaram {} quadrados (coluna, linha): {changed:?}", changed.len()));
                }
                for tile in changed {
                    *self.tiles.entry(tile).or_default() += 1;
                }
            }
            Some(_) => line(&format!("imagem {number}: a janela mudou de tamanho: {}", window::summary(window))),
            None => {}
        }
    }

    pub fn finish(&self, most: usize) {
        let count = self.times.len();
        let total: Duration = self.times.iter().sum();
        let mean = total.checked_div(count as u32).unwrap_or_default();
        let longest = self.times.iter().max().copied().unwrap_or_default();
        line(&format!("imagens: {count}; captura média {mean:?}, máxima {longest:?}; de uma só cor: {}", self.uniform));
        line(&format!("quadrados que mudaram (e quantas vezes): {:?}", self.tiles));
        line(&format!("consent.exe ao mesmo tempo, no máximo: {most}"));
        let used = processor().saturating_sub(self.processor);
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let share = 100.0 * used.as_secs_f64() / self.started.elapsed().as_secs_f64().max(0.001);
        let whole = share / cores as f64;
        line(&format!("processador: {used:?} ({share:.1} % de um núcleo, {whole:.1} % de {cores}); memória máxima: {} KiB", memory()));
    }
}
