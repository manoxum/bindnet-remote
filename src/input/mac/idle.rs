use std::time::Duration;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
}

/// Eventos da sessão, venham de onde vierem, e de qualquer tipo.
const SESSION: i32 = 0;
const ANY: u32 = u32::MAX;

/// Há quanto tempo ninguém mexe no computador.
#[derive(Default)]
pub struct Idle;

impl Idle {
    pub async fn read(&mut self) -> Option<Duration> {
        // SAFETY: só lê um relógio do sistema.
        Duration::try_from_secs_f64(unsafe { CGEventSourceSecondsSinceLastEventType(SESSION, ANY) }).ok()
    }
}
