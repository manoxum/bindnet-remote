use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use super::pace::Pace;
use super::quality::Quality;
use super::{Casts, Media, Output, share};
use crate::input::span::Wanted;
use crate::link::{Session, Set};
use crate::sound::hear;
use crate::wire::frames::{AUDIO, VIEW_INFO};
use crate::wire::messages::ViewRequest;
use change::Showing;
use lost::lost;
use phone::info;
pub use phone::show_phone;

mod change;
mod lost;
mod phone;

/// Tempo para a fila escoar antes de recomeçar.
const DRAIN: Duration = Duration::from_millis(150);

/// Mostra este computador a um nó, com o som à parte: a imagem recomeça sem o interromper. Num
/// monitor extra o som é o da placa que o nó já é (ver hub/sound.rs).
pub async fn stream(casts: Arc<Casts>, viewer: String, request: ViewRequest, wanted: Wanted, links: Arc<Set>) {
    let session = Session::of_view(&request);
    // O monitor extra sobrevive a este pedido: fica até a sessão de ecrã externo acabar.
    let extension = match request.extend {
        false => None,
        true => match casts.host.extension(&viewer, wanted).await {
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
        _ = show(&links, session, |rate, output, pace| {
            let (casts, extension) = (casts.clone(), extension.clone());
            async move {
                match &extension {
                    // O monitor extra é só de quem o vê.
                    Some(extension) => share(casts.host.clone(), request, rate, output, pace, Some(extension)).await,
                    None => casts.watch(request, rate, output, pace).await,
                }
            }
        }) => {}
        _ = sound => {}
    }
}

/// Se a rede não acompanha, passa a menos qualidade em vez de acumular atraso; e volta a subir quando
/// cabe. A imagem de antes continua até a nova estar pronta.
pub(crate) async fn show<Capture: Future<Output = ()>>(links: &Arc<Set>, session: Session, capture: impl Fn(u32, Output, Arc<Pace>) -> Capture) {
    let mut quality = Quality::default();
    let (mut fresh, mut ready, last) = (true, None, Arc::default());
    loop {
        let link = links.of(session);
        if let Some(link) = &link {
            quality.travel(link.medium.kind == "bluetooth");
            if std::mem::take(&mut fresh) && matches!(link.medium.kind, "network" | "gateway" | "p2p") {
                quality.begin(link.fits(), link.measured(), link.medium.kind != "network");
            }
        }
        let rate = quality.rate();
        let mut now = match ready.take().filter(|next: &Showing<Capture>| next.rate == rate) {
            Some(next) => next,
            None => Showing::open(links, session, rate, Arc::clone(&last), &capture),
        };
        let pace = now.pace.clone();
        let end = tokio::select! {
            end = now.send(links, &link) => end,
            kbps = pace.overrun(rate) => {
                if let Some(link) = links.of(session) {
                    link.fitted(kbps);
                }
                quality.fit(kbps);
                None
            }
            _ = sleep(quality.steady), if quality.step > 0 => {
                if let Some(link) = links.of(session) {
                    link.fitted(0);
                }
                quality.climb();
                None
            }
        };
        let end = match end {
            Some(end) => end,
            None => match now.replaced(links, session, &link, quality.rate(), &capture).await {
                Ok(next) => {
                    ready = Some(next);
                    continue;
                }
                Err(end) => end,
            },
        };
        match end {
            End::Finished => return,
            End::Moved => {
                // O canal antigo ainda anda: a imagem continua por lá até haver outra para o novo.
                let Some(old) = link.clone().filter(|link| link.alive()) else { continue };
                if let Some(new) = links.of(session) {
                    quality.travel(new.medium.kind == "bluetooth");
                }
                now.pace.keep(old);
                match now.replaced(links, session, &link, quality.rate(), &capture).await {
                    Ok(next) => ready = Some(next),
                    Err(End::Finished) => return,
                    Err(_) => {}
                }
            }
            End::Slow => {
                drop(now);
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
