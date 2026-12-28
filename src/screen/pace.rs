use std::future::poll_fn;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::{Instant, sleep, timeout};

use super::quality::Quality;
use crate::link::{Link, Session, Set};

/// Quanto se espera por espaço antes de voltar a ver qual é o canal.
const LOOK: Duration = Duration::from_millis(100);
/// Tempo em que se mede o que o canal leva.
const WINDOW: Duration = Duration::from_millis(1200);

/// Compasso da imagem: só se vai buscar a seguinte ao codificador quando a anterior começou a
/// sair. Com a rede cheia o codificador para, e o que se perde são imagens por codificar: as
/// que saem são sempre recentes e nenhuma depende de uma que se deitou fora.
pub struct Pace {
    road: Road,
    /// Há uma imagem entregue que ainda não chegou à fila do canal.
    handed: AtomicBool,
    settled: Notify,
    /// Tempo passado à espera de espaço, em microssegundos.
    held: AtomicU64,
    /// O canal de antes, enquanto a imagem não passa para o novo.
    kept: Mutex<Option<Arc<Link>>>,
}

/// Por onde sai a imagem.
enum Road {
    One(Arc<Set>, Session),
    /// Uma captura para vários: segue quem tiver espaço primeiro. Quem fica para trás desce de
    /// qualidade, e passa a ter a sua.
    Many(Arc<dyn Fn() -> Vec<Arc<Pace>> + Send + Sync>),
}

impl Pace {
    /// O de uma captura partilhada; `seats` diz o de cada um que a vê agora.
    pub fn shared(seats: impl Fn() -> Vec<Arc<Pace>> + Send + Sync + 'static) -> Arc<Pace> {
        Pace::along(Road::Many(Arc::new(seats)))
    }

    fn along(road: Road) -> Arc<Pace> {
        Arc::new(Pace { road, handed: AtomicBool::new(false), settled: Notify::new(), held: AtomicU64::new(0), kept: Mutex::default() })
    }

    pub fn new(links: Arc<Set>, session: Session) -> Arc<Pace> {
        Pace::along(Road::One(links, session))
    }

    /// Continua por este canal, mesmo que a sessão já vá por outro, até ele cair.
    pub fn keep(&self, link: Arc<Link>) {
        *self.kept.lock().unwrap() = Some(link);
    }

    /// Por onde sai a imagem agora.
    pub fn link(&self) -> Option<Arc<Link>> {
        if let Some(kept) = self.kept.lock().unwrap().as_ref().filter(|link| link.alive()) {
            return Some(kept.clone());
        }
        match &self.road {
            Road::One(links, session) => links.of(*session),
            Road::Many(_) => None,
        }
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
        self.settle().await;
        if let Road::Many(seats) = &self.road {
            // Quem entra ou sai entretanto conta na volta seguinte.
            while timeout(LOOK, first(seats())).await.is_err() {}
            return;
        }
        self.own().await;
    }

    async fn settle(&self) {
        while self.handed.load(Ordering::Relaxed) {
            self.settled.notified().await;
        }
    }

    async fn own(&self) {
        self.settle().await;
        let mut since = Instant::now();
        loop {
            let done = match self.link() {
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
            let Some(link) = self.link() else {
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

/// Acaba quando um deles tiver espaço; sem ninguém, nunca.
async fn first(seats: Vec<Arc<Pace>>) {
    let mut rooms: Vec<Pin<Box<dyn Future<Output = ()> + Send>>> = seats.into_iter().map(|seat| Box::pin(async move { seat.own().await }) as _).collect();
    poll_fn(|context| if rooms.iter_mut().any(|room| room.as_mut().poll(context).is_ready()) { Poll::Ready(()) } else { Poll::Pending }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Medium;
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
    async fn a_shared_capture_follows_whoever_has_room() {
        let ((slow, a), (_free, b)) = (paced(), paced());
        assert!(slow.send_media(VIDEO, vec![0; 100], 1000));
        let shared = Pace::shared({
            let seats = [a.clone(), b.clone()];
            move || seats.to_vec()
        });
        assert!(timeout(Duration::from_millis(1), shared.room()).await.is_ok(), "quem está lento não atrasa os outros");
        // Entre a captura e a plateia há uma imagem: não se vai buscar outra.
        shared.handed();
        assert!(timeout(Duration::from_millis(500), shared.room()).await.is_err());
        b.handed();
        shared.queued();
        assert!(timeout(Duration::from_millis(500), shared.room()).await.is_err(), "ninguém tem espaço");
        b.queued();
        assert!(timeout(Duration::from_millis(1), shared.room()).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_free_network_is_never_an_overrun() {
        let (_link, pace) = paced();
        assert!(timeout(Duration::from_secs(60), pace.overrun(20_000)).await.is_err());
    }
}
