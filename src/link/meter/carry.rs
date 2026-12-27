//! Que tipos de conteúdo passaram há pouco por um canal. Olha só para o tipo do quadro.
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::Instant;

use crate::wire::cards::{CAMERA, MICROPHONE};
use crate::wire::frames::{
    ACK, ANSWER, AUDIO, BUTTON, CHUNK, CLIPBOARD, CLIPBOARD_REQUEST, END, ENTER, HELD, KEY, LEAVE, MOTION, OFFER, POINTER, SCROLL, SPEAKER, TEXT, TUNNEL_ACK,
    TUNNEL_DATA, TUNNEL_RESET, VIDEO,
};

/// Os identificadores do estado, pela ordem em que se mostram.
const NAMES: [&str; 6] = ["control", "image", "sound", "clipboard", "files", "services"];
const RECENT: Duration = Duration::from_secs(2);

/// Manutenção e negociação (ping, HELLO, VIEW…) não são conteúdo. O HELD vazio só repõe o
/// estado quando o controle muda de canal.
fn slot(kind: u8, data: &[u8]) -> Option<usize> {
    Some(match kind {
        HELD if data.is_empty() => return None,
        ENTER | LEAVE | MOTION | BUTTON | SCROLL | KEY | HELD | TEXT | POINTER => 0,
        VIDEO | CAMERA => 1,
        AUDIO | SPEAKER | MICROPHONE => 2,
        CLIPBOARD | CLIPBOARD_REQUEST => 3,
        OFFER | ANSWER | CHUNK | ACK | END => 4,
        TUNNEL_DATA | TUNNEL_ACK | TUNNEL_RESET => 5,
        _ => return None,
    })
}

/// Um instante por tipo: marcar não aloca nem tranca, corre a cada quadro.
pub struct Carry {
    started: Instant,
    /// Microssegundos desde `started`, mais um; 0 = nunca.
    last: [AtomicU64; 6],
}

impl Default for Carry {
    fn default() -> Carry {
        Carry { started: Instant::now(), last: Default::default() }
    }
}

impl Carry {
    fn now(&self) -> u64 {
        self.started.elapsed().as_micros() as u64 + 1
    }

    /// Um quadro enviado ou recebido.
    pub fn mark(&self, kind: u8, data: &[u8]) {
        if let Some(at) = slot(kind, data) {
            self.last[at].store(self.now(), Ordering::Relaxed);
        }
    }

    pub fn recent(&self) -> Vec<&'static str> {
        let (now, window) = (self.now(), RECENT.as_micros() as u64);
        let live = |at: &AtomicU64| Some(at.load(Ordering::Relaxed)).is_some_and(|last| last > 0 && now.saturating_sub(last) < window);
        NAMES.iter().zip(&self.last).filter(|(_, at)| live(at)).map(|(name, _)| *name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Set, road};
    use crate::wire::frames::{HELLO, PING, PONG, SHOW_MONITOR, VIEW, VIEW_INFO, VIEW_STOP};

    #[tokio::test(start_paused = true)]
    async fn marks_in_a_fixed_order_and_expires() {
        let carry = Carry::default();
        assert!(carry.recent().is_empty());
        for kind in [TUNNEL_DATA, CHUNK, CLIPBOARD, SPEAKER, VIDEO, MOTION] {
            carry.mark(kind, &[1]);
        }
        assert_eq!(carry.recent(), NAMES);
        tokio::time::advance(Duration::from_millis(1500)).await;
        carry.mark(AUDIO, &[1]);
        tokio::time::advance(Duration::from_millis(600)).await;
        assert_eq!(carry.recent(), ["sound"]);
        tokio::time::advance(RECENT).await;
        assert!(carry.recent().is_empty());
    }

    #[tokio::test]
    async fn upkeep_does_not_count() {
        let carry = Carry::default();
        for kind in [HELLO, PING, PONG, VIEW, VIEW_STOP, VIEW_INFO, SHOW_MONITOR, HELD, 0, 255] {
            carry.mark(kind, &[]);
        }
        assert!(carry.recent().is_empty());
    }

    #[tokio::test]
    async fn both_ends_of_a_link_see_what_passed() {
        let (mine, theirs) = (Set::new(true), Set::new(false));
        let ignore = || -> road::Receive { Box::new(|_, _, _| {}) };
        let road = road::build("cabo", 1e7, 0, &mine, &theirs, ignore(), ignore()).await;
        road.near.send(CLIPBOARD, vec![1]);
        let far = theirs.links().remove(0);
        for _ in 0..200 {
            if !far.carries().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Os pings que entretanto passaram não aparecem.
        assert_eq!((road.near.carries(), far.carries()), (vec!["clipboard"], vec!["clipboard"]));
    }

    #[test]
    #[ignore = "bancada manual: imprime tempos"]
    fn mark_bench() {
        let (carry, count) = (Carry::default(), 10_000_000_u32);
        let start = std::time::Instant::now();
        for at in 0..count {
            carry.mark(std::hint::black_box([MOTION, VIDEO, AUDIO][at as usize % 3]), &[1]);
        }
        println!("marcar: {:.1} ns por quadro", start.elapsed().as_nanos() as f64 / f64::from(count));
    }
}
