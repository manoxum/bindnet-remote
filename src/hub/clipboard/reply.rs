//! A resposta a um pedido nosso (texto ou imagem) só se escreve se o que está copiado aqui for ainda
//! o de quando se pediu: um Print Screen feito entretanto não se perde. Os ficheiros têm a mesma regra
//! em `incoming::publish`.
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::shared::{agreed, shares};
use super::{ASKED, State};
use crate::clipboard::files::{self, Copied};
use crate::clipboard::{self, image};
use crate::hub::Hub;
use crate::wire::frames::{CLIPBOARD_REQUEST, MAX_CLIPBOARD};

/// Uma imagem grande por um canal lento ainda cabe; depois disto já não é a resposta.
const WAITS: Duration = Duration::from_secs(60);
/// Quem manda logo cada cópia responde depressa ou não tem nada de novo: o que vier depois é uma cópia
/// nova, e não se pode perder por um pedido antigo.
const WAITS_SHARED: Duration = Duration::from_secs(5);

/// O que está copiado. Duas imagens dizem-se iguais ao sistema: distingue-as o conteúdo.
pub(super) type Seen = (Option<Copied>, Option<u64>);

pub struct Reply {
    at: Instant,
    waits: Duration,
    before: JoinHandle<Seen>,
    /// Mandou-se algo mais novo depois de pedir, ou ainda ia a caminho: o outro responde com o antigo.
    overtaken: bool,
}

impl Reply {
    /// Lê à parte, longe do fio do rato e do teclado.
    pub fn new(overtaken: bool, shared: bool) -> Reply {
        Reply { at: Instant::now(), waits: if shared { WAITS_SHARED } else { WAITS }, before: tokio::spawn(seen()), overtaken }
    }
}

impl State {
    pub(super) fn overtake(&mut self) {
        if let Some(reply) = &mut self.reply {
            reply.overtaken = true;
        }
    }

    /// Contra o que se compara um lote de ficheiros. `None`: já não é a resposta, não se escreve.
    pub(super) fn baseline(&mut self) -> Option<JoinHandle<Seen>> {
        self.answered().map(|reply| reply.map_or_else(|| tokio::spawn(seen()), |reply| reply.before))
    }

    /// Chegou texto ou uma imagem. `None`: não se escreve. Senão, o pedido a que responde, se algum.
    pub(super) fn answered(&mut self) -> Option<Option<Reply>> {
        let reply = self.reply.take().filter(|reply| reply.at.elapsed() < reply.waits);
        let old = reply.as_ref().is_some_and(|reply| reply.overtaken || self.pictures.sending());
        (!old).then_some(reply)
    }
}

impl Hub {
    pub(in crate::hub) fn paste(&mut self, node: &str, data: Vec<u8>) {
        let held = self.session.locks.held(node);
        let Some(peer) = self.peers.get_mut(node) else { return };
        let asked = peer.clip.asked.take().is_some_and(|at| at.elapsed() < ASKED);
        let Ok(text) = String::from_utf8(data) else { return };
        if peer.node.clipboard
            && (peer.node.drives_me() || asked || agreed(&peer.node) && !peer.gated() && !held)
            && text.len() <= MAX_CLIPBOARD
            && text != peer.clip.text
        {
            let Some(reply) = peer.clip.answered() else { return };
            peer.clip.text.clone_from(&text);
            self.shared.came_text(&text);
            peer.clip.pictures = Default::default();
            (peer.clip.sending, peer.clip.sent) = (None, Default::default());
            eprintln!("área de transferência: texto recebido");
            let done = self.written(node);
            write_unless_changed(reply, async move {
                clipboard::write(&text).await;
                done();
            });
        }
    }

    pub fn request_clipboard(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node)
            && peer.node.syncs()
            && !peer.node.mobile
        {
            peer.clip.asked = Some(Instant::now());
            peer.clip.reply = Some(Reply::new(peer.clip.pictures.sending(), shares(peer)));
            peer.clip.inbound.ask();
            peer.links.send(CLIPBOARD_REQUEST, vec![]);
        }
    }
}

/// Sem pedido (quem controla este computador mandou) escreve-se logo.
pub(super) fn write_unless_changed(reply: Option<Reply>, write: impl Future<Output = ()> + Send + 'static) {
    // Uma de cada vez: a abrir o PowerShell, a segunda cópia podia acabar antes da primeira.
    static TURN: Mutex<()> = Mutex::const_new(());
    tokio::spawn(async move {
        let _turn = TURN.lock().await;
        if let Some(reply) = reply {
            // Sem ter lido o que lá estava não se sabe se mudou: não se passa por cima.
            let Ok(before @ (Some(_), _)) = reply.before.await else { return };
            if seen().await != before {
                return;
            }
        }
        write.await;
    });
}

pub(super) async fn seen() -> Seen {
    let copied = files::read_any().await;
    let picture = match copied {
        Some(Copied::Other(_)) => image::read().await.map(|png| {
            let mut hash = DefaultHasher::new();
            png.hash(&mut hash);
            hash.finish()
        }),
        _ => None,
    };
    (copied, picture)
}
