use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::{Instant, sleep, timeout};

use super::quality::Quality;
use crate::link::{Session, Set};

/// Quanto se espera por espaço antes de voltar a ver qual é o canal.
const LOOK: Duration = Duration::from_millis(100);
/// Tempo em que se mede o que o canal leva.
const WINDOW: Duration = Duration::from_millis(1200);

/// Compasso da imagem: só se vai buscar a seguinte ao codificador quando a anterior começou a
/// sair. Com a rede cheia o codificador para, e o que se perde são imagens por codificar: as
/// que saem são sempre recentes e nenhuma depende de uma que se deitou fora.
pub struct Pace {
    links: Arc<Set>,
    session: Session,
    /// Há uma imagem entregue que ainda não chegou à fila do canal.
    handed: AtomicBool,
    settled: Notify,
    /// Tempo passado à espera de espaço, em microssegundos.
    held: AtomicU64,
}

impl Pace {
    pub fn new(links: Arc<Set>, session: Session) -> Arc<Pace> {
        Arc::new(Pace { links, session, handed: AtomicBool::new(false), settled: Notify::new(), held: AtomicU64::new(0) })
    }

    pub fn handed(&self) {
        self.handed.store(true, Ordering::Relaxed);
    }

    pub fn queued(&self) {
        self.handed.store(false, Ordering::Relaxed);
        self.settled.notify_one();
    }

    /// Espera por espaço para mais uma imagem.
    pub async fn room(&self) {
        while self.handed.load(Ordering::Relaxed) {
            self.settled.notified().await;
        }
        let mut since = Instant::now();
        loop {
            let done = match self.links.of(self.session) {
                Some(link) => timeout(LOOK, link.room()).await.is_ok(),
                None => {
                    sleep(LOOK).await;
                    false
                }
            };
            self.held.fetch_add(since.elapsed().as_micros() as u64, Ordering::Relaxed);
            since = Instant::now();
            if done {
                return;
            }
        }
    }

    /// Acaba quando a rede não leva `rate`, com o débito que levou, em kbit/s.
    pub async fn overrun(&self, rate: u32) -> u32 {
        loop {
            let Some(link) = self.links.of(self.session) else {
                sleep(LOOK).await;
                continue;
            };
            let (held, passed, since) = (self.held.load(Ordering::Relaxed), link.passed(), Instant::now());
            sleep(WINDOW).await;
            let held = Duration::from_micros(self.held.load(Ordering::Relaxed) - held);
            let kbps = ((link.passed() - passed) as f64 * 8.0 / 1000.0 / since.elapsed().as_secs_f64()) as u32;
            // Calado não é lento: um canal que caiu não diz nada sobre a rede.
            if held > since.elapsed() * 6 / 10 && !link.stale() && link.alive() && Quality::fitting(kbps) < rate {
                return kbps;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Link, Medium};
    use crate::wire::frames::VIDEO;

    fn paced() -> (Arc<Link>, Arc<Pace>) {
        let (links, link) = (Set::new(true), Link::new(Medium { kind: "network", name: "a".into() }, "a".into(), "a".into(), true));
        links.add(link.clone());
        (link, Pace::new(links, Session::Control))
    }

    #[tokio::test(start_paused = true)]
    async fn the_next_picture_waits_for_the_one_before_and_that_measures_the_network() {
        let (link, pace) = paced();
        // Canal livre: não custa tempo nenhum.
        let start = Instant::now();
        pace.room().await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        // Entregue mas ainda fora da fila também conta.
        pace.handed();
        assert!(timeout(Duration::from_millis(1), pace.room()).await.is_err());
        assert!(link.send_media(VIDEO, vec![0; 100], 1000));
        pace.queued();
        assert!(timeout(Duration::from_millis(500), pace.room()).await.is_err(), "há uma à espera");
        // Com espera a mais e quase nada a passar, desce-se.
        let waiting = async { while timeout(Duration::from_secs(9), pace.room()).await.is_err() {} };
        let kbps = tokio::select! { kbps = pace.overrun(20_000) => kbps, _ = waiting => unreachable!() };
        assert_eq!(kbps, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_free_network_is_never_an_overrun() {
        let (_link, pace) = paced();
        assert!(timeout(Duration::from_secs(60), pace.overrun(20_000)).await.is_err());
    }
}
