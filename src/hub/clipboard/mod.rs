//! A área de transferência entre nós: texto e ficheiros, cada um com a sua permissão.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{Event, Hub, peer::Task};
use crate::clipboard::{self, files};
use crate::ipc::Node;
use crate::link::Set;
use crate::wire::frames::{CLIPBOARD, CLIPBOARD_REQUEST, MAX_CLIPBOARD};

mod incoming;
mod outgoing;

pub use incoming::{Inbound, Whole};

/// Só se aceita texto que se pediu há pouco.
const ASKED: Duration = Duration::from_secs(5);

pub enum News {
    /// Ficheiros copiados aqui, para enviar.
    Local(Vec<PathBuf>),
    /// Os mesmos, com o tamanho e a data já lidos do disco.
    Marked(Vec<PathBuf>, u64),
    /// Começou a chegar um lote: guarda-se o que está copiado, para não passar por cima de outra coisa.
    Started(u32),
    Arrived(Whole),
}

/// O que se sabe da área de transferência em relação a um nó.
pub struct State {
    /// O último texto trocado com ele.
    text: String,
    asked: Option<Instant>,
    /// Os ficheiros que se lhe estão a enviar ou enviaram: a mesma seleção não se repete.
    sending: Option<Task>,
    sent: outgoing::Sent,
    /// A pessoa já foi avisada de uma recusa; volta a sê-lo depois de um envio que corra bem.
    warned: outgoing::Warned,
    before: Option<(u32, JoinHandle<Option<files::Copied>>)>,
    pub inbound: Arc<Inbound>,
    /// Os envios largados na borda, um de cada vez (o outro lado junta um lote de cada vez).
    thrown: Vec<Task>,
    turn: Arc<tokio::sync::Mutex<()>>,
}

impl State {
    pub fn new(node: &Node, dir: &Path, links: Arc<Set>, events: &UnboundedSender<Event>) -> State {
        let inbound = Arc::new(Inbound::new(&node.id, dir, links, events.clone()));
        let (sent, warned, turn) = (Default::default(), Default::default(), Default::default());
        let state = State { text: String::new(), asked: None, sending: None, sent, warned, before: None, inbound, thrown: vec![], turn };
        state.inbound.agree(node);
        state
    }

    /// O acordo mudou: o que deixou de cobrir acaba já.
    pub fn update(&mut self, node: &Node) {
        self.inbound.agree(node);
        if !node.clipboard_files {
            (self.sending, self.sent) = (None, Default::default());
            self.thrown.clear();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.inbound.revoke();
    }
}

impl Hub {
    /// Lê o que está copiado aqui e oferece-o a um nó, se for novo para ele.
    pub fn copy_to(&self, node: &str) {
        let Some(peer) = self.peers.get(node) else { return };
        let texts = peer.node.clipboard;
        let takes_files = peer.node.clipboard_files && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.copies_files);
        let (node, events) = (node.to_string(), self.events.clone());
        tokio::spawn(async move {
            let copied = if takes_files { files::read_any().await } else { clipboard::read().await.map(files::Copied::Text) };
            let _ = events.send(match copied {
                Some(files::Copied::Text(text)) if texts => Event::Copied { node, text },
                Some(files::Copied::Files(paths)) if takes_files => Event::Clip { node, news: News::Local(paths) },
                _ => return,
            });
        });
    }

    /// Envia a um nó o que foi largado na borda dele, se o interruptor e a versão o deixarem.
    pub fn throw_files(&mut self, node: &str, paths: Vec<PathBuf>) {
        let fits = |peer: &&mut super::Peer| peer.takes_drops() && peer.node.clipboard_files;
        if let Some(peer) = self.peers.get_mut(node).filter(fits) {
            outgoing::throw(peer, paths);
        }
    }

    pub fn offer_clipboard(&mut self, node: &str, text: String) {
        if let Some(peer) = self.peers.get_mut(node)
            // Entre computadores não se repõe o que já lá está; num celular foi a pessoa que pediu.
            && (peer.node.mobile || peer.clip.text != text)
        {
            peer.links.send(CLIPBOARD, text.clone().into_bytes());
            peer.clip.text = text;
            (peer.clip.sending, peer.clip.sent) = (None, Default::default());
        }
    }

    pub(super) fn paste(&mut self, node: &str, data: Vec<u8>) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let asked = peer.clip.asked.take().is_some_and(|at| at.elapsed() < ASKED);
        let Ok(text) = String::from_utf8(data) else { return };
        if peer.node.clipboard && (peer.node.drives_me() || asked) && text.len() <= MAX_CLIPBOARD && text != peer.clip.text {
            peer.clip.text.clone_from(&text);
            tokio::spawn(async move { clipboard::write(&text).await });
        }
    }

    pub fn request_clipboard(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node)
            && peer.node.syncs()
            && !peer.node.mobile
        {
            peer.clip.asked = Some(Instant::now());
            peer.clip.inbound.ask();
            peer.links.send(CLIPBOARD_REQUEST, vec![]);
        }
    }

    pub fn clip_news(&mut self, node: &str, news: News) {
        let dir = self.dir.clone();
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.clipboard_files && !peer.node.mobile) else { return };
        match news {
            News::Local(paths) => outgoing::look(&self.events, node, paths),
            News::Marked(paths, mark) => outgoing::offer(peer, &dir, paths, mark),
            News::Started(batch) => peer.clip.before = Some((batch, tokio::spawn(files::read_any()))),
            News::Arrived(whole) if whole.dropped => drop(tokio::spawn(incoming::keep(whole, dir))),
            News::Arrived(whole) => {
                let Some((_, before)) = peer.clip.before.take().filter(|(batch, _)| *batch == whole.batch) else { return };
                // O que veio dele passa a ser o copiado aqui: o texto igual ao de antes volta a valer.
                peer.clip.text.clear();
                tokio::spawn(incoming::publish(whole, before));
            }
        }
    }
}
