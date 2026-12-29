//! Mudar de qualidade sem parar a imagem. Abrir a captura e o codificador demora mais de um segundo,
//! e a imagem ficava parada esse tempo em cada mudança: numa rede estreita, onde se experimenta
//! subir e se volta a descer, era isso que mais a envelhecia. O mesmo ao passar para outro canal: a de
//! antes continua pelo antigo enquanto ele servir.
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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
    /// O instante da última imagem que saiu, de qualquer captura.
    last: Arc<AtomicU64>,
    /// Quanto se soma aos instantes desta: cada captura conta do seu início.
    shift: Option<u64>,
}

impl<Capture: Future<Output = ()>> Showing<Capture> {
    pub(super) fn open(
        links: &Arc<Set>,
        session: Session,
        rate: u32,
        last: Arc<AtomicU64>,
        capture: &impl Fn(u32, Output, Arc<Pace>) -> Capture,
    ) -> Showing<Capture> {
        let ((output, media), pace) = (unbounded_channel(), Pace::new(links.clone(), session));
        Showing { rate, capture: Box::pin(capture(rate, output, pace.clone())), pace, media, early: VecDeque::new(), last, shift: None }
    }

    async fn next(&mut self) -> Option<Media> {
        if let Some(media) = self.early.pop_front() {
            return Some(media);
        }
        self.arrives().await
    }

    async fn arrives(&mut self) -> Option<Media> {
        tokio::select! {
            biased;
            media = self.media.recv() => media,
            _ = &mut self.capture => self.media.try_recv().ok(),
        }
    }

    /// O instante a dizer: sempre depois do que já saiu. É por ele que o outro lado deita fora o que ainda
    /// chegue da captura anterior pelo canal antigo, e que estragava as imagens da nova.
    fn dated(&mut self, micros: u64) -> u64 {
        let last = self.last.load(Ordering::Relaxed);
        let shift = *self.shift.get_or_insert_with(|| if last > 0 { (last + 1).saturating_sub(micros) } else { 0 });
        self.last.store(micros + shift, Ordering::Relaxed);
        micros + shift
    }

    /// Envia o que a captura dá, até algo mudar.
    pub(super) async fn send(&mut self, links: &Set, link: &Option<Arc<Link>>) -> Option<End> {
        while let Some(media) = self.next().await {
            // A forma da seta não é uma imagem: não conta para o compasso.
            if !matches!(media, Media::Cursor(_)) {
                self.pace.queued();
            }
            let Some(now) = self.pace.link() else { continue };
            if !link.as_ref().is_some_and(|link| Arc::ptr_eq(link, &now)) {
                // Sem esta não se percebiam as seguintes, se a captura continuar pelo canal antigo.
                self.early.push_front(media);
                return Some(End::Moved);
            }
            match media {
                Media::Video { key, micros, data } => {
                    if !now.send_media(VIDEO, frames::video(key, self.dated(micros), &data), backlog(self.rate)) {
                        return Some(End::Slow);
                    }
                }
                media => drop(links.send(VIEW_INFO, info(media))),
            }
        }
        Some(End::Finished)
    }

    /// Abre outra captura a `rate` e continua a mostrar esta, por `link`, até ela ter a primeira imagem. Se a
    /// nova não abre, recomeça-se como antes, e o problema diz-se então.
    pub(super) async fn replaced(
        &mut self,
        links: &Arc<Set>,
        session: Session,
        link: &Option<Arc<Link>>,
        rate: u32,
        capture: &impl Fn(u32, Output, Arc<Pace>) -> Capture,
    ) -> Result<Showing<Capture>, End> {
        let mut next = Showing::open(links, session, rate, self.last.clone(), capture);
        let end = tokio::select! {
            biased;
            opened = next.opened() => return if opened { Ok(next) } else { Err(End::Moved) },
            end = self.send(links, link) => end.unwrap_or(End::Moved),
        };
        // Esta já não serve, mas a nova vai a meio: recomeçar outra demorava mais.
        if matches!(end, End::Moved) && next.opened().await { Ok(next) } else { Err(end) }
    }

    /// Espera pela primeira imagem; `false` se não vem. O que chegou fica guardado, mesmo largado a meio.
    async fn opened(&mut self) -> bool {
        while let Some(media) = self.arrives().await {
            let (first, failed) = (matches!(media, Media::Video { .. }), matches!(media, Media::Problem(_)));
            self.early.push_back(media);
            if first || failed {
                return first;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
