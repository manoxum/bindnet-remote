//! Dois relógios: o que conta o tempo suspenso, para medir falhas, e o do calendário, para
//! comparar com o carimbo do backend (que é deste mesmo computador).
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn wall() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// Desde o arranque do computador, a contar também o tempo suspenso.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn awake() -> Duration {
    #[cfg(target_os = "linux")]
    const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
    #[cfg(target_os = "macos")]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: o relógio existe e `time` é nosso.
    unsafe { libc::clock_gettime(CLOCK, &mut time) };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

/// No Windows o contador de alto desempenho continua a contar durante a suspensão.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn awake() -> Duration {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed()
}
