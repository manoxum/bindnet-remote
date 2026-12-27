//! Mudar de qualidade sem parar a imagem. Abrir a captura e o codificador demora mais de um segundo,
//! e a imagem ficava parada esse tempo em cada mudança: numa rede estreita, onde se experimenta
//! subir e se volta a descer, era isso que mais a envelhecia.
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::phone::info;
use super::{End, backlog};
use crate::link::{Link, Session, Set};
use crate::screen::pace::Pace;
use crate::screen::{Media, Output};
use crate::wire::frames::{self, VIDEO, VIEW_INFO};

/// Uma captura a correr, a um débito.
pub(super) struct Showing<Capture> {
    pub(super) rate: u32,
    pub(super) pace: Arc<Pace>,
    capture: Pin<Box<Capture>>,
    media: UnboundedReceiver<Media>,
    /// O que saiu enquanto ainda se via a anterior: até à primeira imagem, que é completa.
    early: VecDeque<Media>,
}

impl<Capture: Future<Output = ()>> Showing<Capture> {
    pub(super) fn open(links: &Arc<Set>, session: Session, rate: u32, capture: &impl Fn(u32, Output, Arc<Pace>) -> Capture) -> Showing<Capture> {
        let ((output, media), pace) = (unbounded_channel(), Pace::new(links.clone(), session));
        Showing { rate, capture: Box::pin(capture(rate, output, pace.clone())), pace, media, early: VecDeque::new() }
    }

    async fn next(&mut self) -> Option<Media> {
        if let Some(media) = self.early.pop_front() {
            return Some(media);
        }
        tokio::select! {
            biased;
            media = self.media.recv() => media,
            _ = &mut self.capture => self.media.try_recv().ok(),
        }
    }

    /// Envia o que a captura dá, até algo mudar.
    pub(super) async fn send(&mut self, links: &Set, session: Session, link: &Option<Arc<Link>>) -> Option<End> {
        while let Some(media) = self.next().await {
            self.pace.queued();
            let Some(now) = links.of(session) else { continue };
            if !link.as_ref().is_some_and(|link| Arc::ptr_eq(link, &now)) {
                return Some(End::Moved);
            }
            match media {
                Media::Video { key, micros, data } => {
                    if !now.send_media(VIDEO, frames::video(key, micros, &data), backlog(self.rate)) {
                        return Some(End::Slow);
                    }
                }
                media => drop(links.send(VIEW_INFO, info(media))),
            }
        }
        Some(End::Finished)
    }

    /// Abre outra captura a `rate` e continua a mostrar esta até ela ter a primeira imagem. Se a
    /// nova não abre, recomeça-se como antes, e o problema diz-se então.
    pub(super) async fn replaced(
        &mut self,
        links: &Arc<Set>,
        session: Session,
        link: &Option<Arc<Link>>,
        rate: u32,
        capture: &impl Fn(u32, Output, Arc<Pace>) -> Capture,
    ) -> Result<Showing<Capture>, End> {
        let mut next = Showing::open(links, session, rate, capture);
        tokio::select! {
            biased;
            opened = next.opened() => if opened { Ok(next) } else { Err(End::Moved) },
            end = self.send(links, session, link) => Err(end.unwrap_or(End::Moved)),
        }
    }

    /// Espera pela primeira imagem; `false` se não vem.
    async fn opened(&mut self) -> bool {
        let mut waiting = VecDeque::new();
        while let Some(media) = self.next().await {
            let (first, failed) = (matches!(media, Media::Video { .. }), matches!(media, Media::Problem(_)));
            waiting.push_back(media);
            if first || failed {
                self.early = waiting;
                return first;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::{Instant, sleep};

    use super::*;
    use crate::link::Medium;

    /// Uma captura que demora a abrir e depois dá uma imagem de 20 em 20 ms, marcada com o débito.
    async fn fake(rate: u32, output: Output) {
        sleep(Duration::from_millis(1500)).await;
        for n in 0.. {
            let media = Media::Video { key: n == 0, micros: 0, data: Arc::new(rate.to_be_bytes().to_vec()) };
            if output.send(media).is_err() {
                return;
            }
            sleep(Duration::from_millis(20)).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_picture_goes_on_until_the_next_quality_is_ready() {
        let (links, link) = (Set::new(true), Link::new(Medium { kind: "network", name: "a".into() }, "a".into(), "a".into(), true));
        links.add(link.clone());
        let capture = |rate, output, _: Arc<Pace>| fake(rate, output);
        let mut now = Showing::open(&links, Session::Control, 5000, &capture);
        assert!(now.opened().await);
        let (work, seen) = (Some(link.clone()), Instant::now());
        let changing = async {
            let mut next = now.replaced(&links, Session::Control, &work, 2500, &capture).await.ok().expect("não mudou");
            next.send(&links, Session::Control, &work).await;
        };
        let (mut rates, mut last, mut worst) = (vec![], seen, Duration::ZERO);
        let watching = async {
            while seen.elapsed() < Duration::from_secs(4) {
                let (kind, data) = link.queue.next().await;
                if kind == VIDEO {
                    (worst, last) = (worst.max(last.elapsed()), Instant::now());
                    rates.push(data[data.len() - 4..].to_vec());
                }
            }
        };
        tokio::select! { _ = changing => unreachable!("a captura não acaba"), _ = watching => {} }
        assert!(worst <= Duration::from_millis(40), "a imagem parou {worst:?}");
        rates.dedup();
        assert_eq!(rates, [5000u32.to_be_bytes(), 2500u32.to_be_bytes()]);
    }
}
