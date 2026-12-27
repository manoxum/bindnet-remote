use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::sleep;

use super::pace::Pace;
use super::quality::Quality;
use super::{Media, Output, record, share, viewer};
use crate::input::Host;
use crate::input::span::Wanted;
use crate::link::{Link, Session, Set};
use crate::sound::hear;
use crate::wire::frames::{self, AUDIO, VIDEO, VIEW_INFO};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

/// Tempo para a fila escoar antes de recomeçar.
const DRAIN: Duration = Duration::from_millis(150);

/// Mostra este computador a um nó, com o som à parte: a imagem recomeça sem o interromper. Num
/// monitor extra o som é o da placa que o nó já é (ver hub/sound.rs).
pub async fn stream(host: Arc<Host>, viewer: String, request: ViewRequest, wanted: Wanted, links: Arc<Set>) {
    let session = Session::of_view(&request);
    // O monitor extra sobrevive a este pedido: fica até a sessão de ecrã externo acabar.
    let extension = match request.extend {
        false => None,
        true => match host.extension(&viewer, wanted).await {
            Ok(extension) => Some(extension),
            Err(problem) => {
                links.send(VIEW_INFO, info(Media::Problem(format!("{problem:#}"))));
                return;
            }
        },
    };
    let sound = async {
        match request.audio {
            true => hear(None, links.clone(), session, AUDIO).await,
            false => std::future::pending().await,
        }
    };
    tokio::select! {
        _ = show(&links, session, |rate, output, pace| share(host.clone(), request, rate, output, pace, extension.as_ref())) => {}
        _ = sound => {}
    }
}

/// Se a rede não acompanha, recomeça por uma imagem completa, com menos qualidade se voltar a
/// falhar, em vez de acumular atraso.
async fn show<Capture: Future<Output = ()>>(links: &Arc<Set>, session: Session, capture: impl Fn(u32, Output, Arc<Pace>) -> Capture) {
    let mut quality = Quality::default();
    let mut fresh = true;
    loop {
        let link = links.of(session);
        if let Some(link) = &link {
            quality.travel(link.medium.kind == "bluetooth");
            if std::mem::take(&mut fresh) && matches!(link.medium.kind, "network" | "gateway") {
                quality.begin(link.fits(), link.measured());
            }
        }
        let (output, media) = unbounded_channel();
        let (rate, pace) = (quality.rate(), Pace::new(links.clone(), session));
        let end = tokio::select! {
            end = send(media, links, session, link.clone(), &pace, backlog(rate)) => end,
            _ = capture(rate, output, pace.clone()) => return,
            kbps = pace.overrun(rate) => {
                if let Some(link) = links.of(session) {
                    link.fitted(kbps);
                }
                quality.fit(kbps);
                continue;
            }
            _ = sleep(quality.steady), if quality.step > 0 => {
                if let Some(link) = links.of(session) {
                    link.fitted(0);
                }
                quality.climb();
                continue;
            }
        };
        match end {
            End::Finished => return,
            End::Moved => {}
            End::Slow => {
                sleep(DRAIN).await;
                if !lost(links, session, link).await {
                    quality.fail();
                }
            }
        }
    }
}

/// Imagem à espera de sair: mais do que um quarto de segundo é atraso que se vê.
fn backlog(rate: u32) -> usize {
    (rate as usize * 1000 / 8 / 4).max(256 << 10)
}

enum End {
    Finished,
    /// A rede deixou de acompanhar: sem uma imagem, as seguintes não se percebem.
    Slow,
    /// O controle passou para outro canal: o que ia no anterior pode ter-se perdido.
    Moved,
}

fn same(a: &Option<Arc<Link>>, b: &Option<Arc<Link>>) -> bool {
    a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
}

/// A fila encheu porque o canal caiu, e não por falta de débito? Espera por saber.
async fn lost(links: &Set, session: Session, link: Option<Arc<Link>>) -> bool {
    while same(&links.of(session), &link) {
        if !link.as_ref().is_some_and(|link| link.silent()) {
            return false;
        }
        sleep(Duration::from_millis(20)).await;
    }
    true
}

async fn send(mut media: UnboundedReceiver<Media>, links: &Set, session: Session, link: Option<Arc<Link>>, pace: &Pace, backlog: usize) -> End {
    while let Some(media) = media.recv().await {
        pace.queued();
        let Some(now) = links.of(session) else { continue };
        if !link.as_ref().is_some_and(|link| Arc::ptr_eq(link, &now)) {
            return End::Moved;
        }
        match media {
            Media::Video { key, micros, data } => {
                if !now.send_media(VIDEO, frames::video(key, micros, &data), backlog) {
                    return End::Slow;
                }
            }
            media => drop(links.send(VIEW_INFO, info(media))),
        }
    }
    End::Finished
}

fn info(media: Media) -> Vec<u8> {
    encode(&match media {
        Media::Info { width, height } => ViewInfo { width, height, error: String::new() },
        Media::Problem(error) => ViewInfo { error, ..ViewInfo::default() },
        _ => ViewInfo::default(),
    })
}

/// Mostra um celular ligado por adb numa janela deste computador.
pub async fn show_phone(serial: String, request: ViewRequest, window: viewer::Screen) {
    let (output, mut media) = unbounded_channel();
    let show = async {
        while let Some(media) = media.recv().await {
            match media {
                Media::Video { key, micros, data } => window.send(VIDEO, &frames::video(key, micros, &data)),
                media => window.send(VIEW_INFO, &info(media)),
            }
        }
    };
    tokio::join!(record(serial, request, output), show);
}
