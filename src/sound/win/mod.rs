//! O som que este Windows está a tocar: o sistema entrega-o (WASAPI) e o Opus comprime-o aqui,
//! em blocos de 5 ms, sem nada para instalar.
pub(crate) mod capture;
mod opus;

use std::thread;

use anyhow::{Result, anyhow};
use tokio::sync::mpsc::channel;

use crate::link::{Session, Set};

/// Pacotes de 5 ms à espera de sair; o que não couber perde-se em vez de atrasar.
const WAITING: usize = 32;

/// Envia o que toca neste computador. Enquanto ele toca o som de outro nó nada sai, senão o
/// som dava voltas sem fim.
pub async fn listen(links: &Set, session: Session, kind: u8) -> Result<()> {
    let (feed, mut packets) = channel(WAITING);
    let worker = thread::Builder::new().name("som".into()).spawn(move || capture::run(&feed))?;
    while let Some(packet) = packets.recv().await {
        if super::player::playing() {
            continue;
        }
        if let Some(link) = links.of(session) {
            link.send_media(kind, packet, super::BACKLOG);
        }
    }
    // O canal fechou porque o fio acabou: diz-se porquê.
    worker.join().map_err(|_| anyhow!("a captura do som rebentou"))?
}
