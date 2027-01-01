//! A imagem copiada: vai pelos blocos confirmados dos ficheiros, que cedem a vez ao rato e ao
//! teclado, com a permissão do texto.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use super::super::Hub;
use super::super::peer::{Peer, Task};
use super::reply;
use super::shared::agreed;
use crate::clipboard::image;
use crate::wire::messages::Clip;

pub enum Picture {
    /// Copiada aqui, em PNG, com a sua marca.
    Local(Arc<[u8]>, u64),
    Arrived(Vec<u8>),
}

/// A última imagem trocada com um nó: não se repete nem lhe volta.
#[derive(Default)]
pub struct Pictures {
    mark: Arc<Mutex<Option<u64>>>,
    sending: Option<Task>,
}

impl Pictures {
    pub(super) fn sending(&self) -> bool {
        self.sending.as_ref().is_some_and(Task::running)
    }
}

pub(super) fn takes(peer: &Peer) -> bool {
    peer.node.clipboard && !peer.node.mobile && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.copies_images)
}

fn mark(png: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    png.hash(&mut hash);
    hash.finish()
}

/// A imagem que está copiada aqui.
pub(super) async fn local() -> Option<Picture> {
    let png = image::read().await?;
    // Uma captura grande demora a resumir: longe do fio do rato e do teclado.
    let mark = tokio::task::spawn_blocking(move || (mark(&png), Arc::from(png))).await.ok()?;
    Some(Picture::Local(mark.1, mark.0))
}

impl Hub {
    pub(super) fn picture(&mut self, node: &str, picture: Picture) {
        let (done, held) = (self.written(node), self.session.locks.held(node));
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.clipboard && !peer.node.mobile) else { return };
        match picture {
            Picture::Local(png, mark) if peer.connected() && takes(peer) => {
                if send(peer, png, mark) {
                    self.paid(node);
                }
            }
            Picture::Local(..) => {}
            Picture::Arrived(png) => {
                // Sem pedido por responder, só a escreve quem controla este computador, o nó cujo ecrã
                // se está a ver aqui, ou um com quem se partilham todas as cópias.
                let drives = peer.node.drives_me() || peer.window.is_some() || agreed(&peer.node) && !peer.gated() && !held;
                let Some(reply) = peer.clip.answered().filter(|reply| drives || reply.is_some()) else { return };
                let mark = mark(&png);
                self.shared.came_picture(&png, mark);
                peer.clip.pictures = Pictures { mark: Arc::new(Mutex::new(Some(mark))), sending: None };
                // O que se copiou antes já lá não está: volta a poder seguir.
                peer.clip.text.clear();
                (peer.clip.sending, peer.clip.sent) = (None, Default::default());
                eprintln!("área de transferência: imagem recebida");
                reply::write_unless_changed(reply, async move {
                    image::write(&png).await;
                    done();
                });
            }
        }
    }
}

/// `true`: passou a seguir.
fn send(peer: &mut Peer, png: Arc<[u8]>, mark: u64) -> bool {
    if *peer.clip.pictures.mark.lock().unwrap() == Some(mark) {
        return false;
    }
    let sent = Arc::new(Mutex::new(Some(mark)));
    peer.clip.pictures = Pictures { mark: sent.clone(), sending: None };
    peer.clip.text.clear();
    peer.clip.overtake();
    (peer.clip.sending, peer.clip.sent) = (None, Default::default());
    let sender = peer.sender.clone();
    peer.clip.pictures.sending = Some(Task::spawn(async move {
        let size = png.len() as u64;
        let clip = Clip { batch: getrandom::u32().unwrap_or(1), image: true, ..Clip::default() };
        match sender.send_part(&mut Cursor::new(png), clip, size).await {
            Ok(()) => eprintln!("área de transferência: imagem enviada"),
            Err(problem) => {
                eprintln!("a imagem copiada não seguiu: {problem:#}");
                *sent.lock().unwrap() = None;
            }
        }
    }));
    true
}
