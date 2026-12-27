//! O computador que mostra o ecrã: captura e codificador a fingir, com os tamanhos medidos no
//! x264, e a forma como a imagem se enviava antes do compasso (`before`).
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, channel, unbounded_channel};
use tokio::time::{Instant, sleep, sleep_until};

use crate::link::{Link, Session, Set};
use crate::screen::{Media, Output, Pace, Quality, show};
use crate::wire::frames::{self, VIDEO};

/// Abrir a captura e o codificador.
const OPENING: Duration = Duration::from_millis(1500);
const FRAME: Duration = Duration::from_micros(16_667);

/// Imagem número `n`, com o débito pedido escrito para a conta da qualidade.
fn picture(n: u32, rate: u32, key: bool) -> Vec<u8> {
    let size = if key { rate as usize * 135 / 10 } else { rate as usize * 1000 / 8 / 60 };
    let mut data = vec![0; size];
    data[..4].copy_from_slice(&n.to_be_bytes());
    data[4..8].copy_from_slice(&rate.to_be_bytes());
    data
}

/// `pace`: só se lê a seguinte quando há espaço. `whole`: de quantas em quantas vai uma completa.
async fn fake(start: Instant, rate: u32, output: Output, pace: Option<Arc<Pace>>, whole: u32) {
    sleep(OPENING).await;
    // O codificador pára quando ninguém lê: uma imagem no tubo e outra presa a escrever.
    let (pipe, mut out) = channel(1);
    let encode = async move {
        for n in 0.. {
            let next = Instant::now() + FRAME;
            let key = n % whole == 0;
            if pipe.send((key, start.elapsed().as_micros() as u64, picture(n, rate, key))).await.is_err() {
                return;
            }
            sleep_until(next).await;
        }
    };
    let read = async move {
        loop {
            if let Some(pace) = &pace {
                pace.room().await;
            }
            let Some((key, micros, data)) = out.recv().await else { return };
            if let Some(pace) = &pace {
                pace.handed();
            }
            if output.send(Media::Video { key, micros, data: Arc::new(data) }).is_err() {
                return;
            }
        }
    };
    tokio::join!(encode, read);
}

pub async fn paced(start: Instant, links: Arc<Set>) {
    show(&links, Session::Control, |rate, output, pace| fake(start, rate, output, Some(pace), 60 * 120)).await;
}

/// O envio da imagem até aqui: recomeça quando a fila enche.
pub async fn before(start: Instant, links: Arc<Set>) {
    let mut quality = Quality::default();
    loop {
        let link = links.of(Session::Control);
        let (output, media) = unbounded_channel();
        let rate = quality.rate();
        let slow = tokio::select! {
            slow = send(media, &links, link.clone(), (rate as usize * 1000 / 8 / 4).max(256 << 10)) => slow,
            _ = fake(start, rate, output, None, 60 * 10) => return,
            _ = sleep(quality.steady), if quality.step > 0 => {
                quality.climb();
                continue;
            }
        };
        if slow {
            sleep(Duration::from_millis(150)).await;
            if !lost(&links, link).await {
                quality.fail();
            }
        }
    }
}

fn same(a: &Option<Arc<Link>>, b: &Option<Arc<Link>>) -> bool {
    a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
}

async fn lost(links: &Set, link: Option<Arc<Link>>) -> bool {
    while same(&links.of(Session::Control), &link) {
        if !link.as_ref().is_some_and(|link| link.silent()) {
            return false;
        }
        sleep(Duration::from_millis(20)).await;
    }
    true
}

async fn send(mut media: UnboundedReceiver<Media>, links: &Set, link: Option<Arc<Link>>, backlog: usize) -> bool {
    while let Some(media) = media.recv().await {
        let Some(now) = links.of(Session::Control) else { continue };
        if !link.as_ref().is_some_and(|link| Arc::ptr_eq(link, &now)) {
            return false;
        }
        if let Media::Video { key, micros, data } = media
            && !now.send_media(VIDEO, frames::video(key, micros, &data), backlog)
        {
            return true;
        }
    }
    false
}
