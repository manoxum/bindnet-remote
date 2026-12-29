use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep_until};

use super::{Cast, Casts, Key};
use crate::screen::Media;
use crate::screen::pace::Pace;

/// Quem chega precisa de uma imagem completa, e pedi-la é abrir outra captura: entradas seguidas
/// partilham a mesma, para não gastar o débito de quem já lá está.
const APART: Duration = Duration::from_secs(1);

/// Uma captura a correr; acaba quando se larga.
pub(super) struct Take {
    pub media: UnboundedReceiver<Media>,
    pub pace: Arc<Pace>,
    pub task: AbortHandle,
}

impl Drop for Take {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn from(next: &mut Option<Take>) -> Option<Media> {
    match next {
        Some(take) => take.media.recv().await,
        None => std::future::pending().await,
    }
}

/// Uma captura para a plateia toda. A de quem chega abre ao lado e só troca quando já tem imagem:
/// quem estava a ver não nota.
pub(super) async fn run(casts: Arc<Casts>, key: Key, cast: Arc<Cast>) {
    let (mut now, mut next, mut opened) = (casts.open(key, &cast), None::<Take>, Instant::now());
    let (mut info, mut coming) = (None, None);
    let mut started = false;
    while !cast.empty() {
        // Sem nenhuma imagem ainda, a primeira serve também a quem entretanto chegou.
        let wanted = started && next.is_none() && cast.someone_waits();
        tokio::select! {
            media = now.media.recv() => match media {
                Some(media) => {
                    started |= matches!(media, Media::Video { .. });
                    cast.deliver(&media, None);
                    // Só depois de contar em cada um: senão a captura adiantava uma imagem.
                    if !matches!(media, Media::Cursor(_)) {
                        now.pace.queued();
                    }
                    if matches!(media, Media::Info { .. }) {
                        info = Some(media);
                    }
                }
                // Parou: quem está a ver volta a pedir ou fica a saber porquê.
                None => return cast.seats.lock().unwrap().clear(),
            },
            media = from(&mut next) => match media {
                Some(media @ Media::Info { .. }) => coming = Some(media),
                Some(media @ Media::Video { key: true, .. }) => {
                    if coming != info {
                        info = coming.take();
                        info.iter().for_each(|info| cast.deliver(info, None));
                    }
                    cast.deliver(&media, info.as_ref());
                    now = next.take().unwrap();
                    now.pace.queued();
                }
                Some(_) => next.iter().for_each(|next| next.pace.queued()),
                None => next = None,
            },
            _ = sleep_until(opened + APART), if wanted => (next, opened) = (Some(casts.open(key, &cast)), Instant::now()),
            _ = cast.joined.notified() => {}
            _ = cast.left.notified() => {}
        }
    }
}
