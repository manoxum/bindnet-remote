//! Cada cópia nova aqui segue logo para todos os nós ligados com quem se partilha a área de
//! transferência: antes só seguia ao passar a borda, e quem copiava e ficava não enviava nada.
use std::path::PathBuf;
use std::sync::Arc;

use super::{Event, News, image};
use crate::clipboard::files::store;
use crate::hub::{Hub, Peer};
use crate::ipc::Node;

mod read;
mod recent;

pub use recent::Shared;
use recent::{sides, text_mark};

/// Ficheiros maiores do que isto não seguem sozinhos: só quando se passa a borda com eles.
pub(super) const MAX_PUSHED: u64 = 32 << 20;
pub enum Fresh {
    Text(String),
    Files(Vec<PathBuf>),
    Picture(Arc<[u8]>, u64),
    /// Ficou só aqui: uma senha, ficheiros grandes ou um tipo que não passa.
    Kept,
}

/// O acordo deixa passar cópias sem que ninguém as peça. Quem só vê não as envia nem as recebe.
pub fn agreed(node: &Node) -> bool {
    !node.mobile && !node.view_only && node.clipboard && (node.controls_me() || node.is_mine_to_control())
}

/// Ele aceita as daqui e manda as dele: o anúncio é por nó, e só o faz quem o acordo deixa.
pub(super) fn shares(peer: &Peer) -> bool {
    agreed(&peer.node) && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.shares_copies)
}

impl Hub {
    /// O rato chegou lá: o que vier a seguir é mais novo do que o que se lhe tinha pedido.
    pub(in crate::hub) fn visited(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| shares(peer)) {
            peer.clip.reply = None;
        }
    }

    pub(super) fn sharers(&self) -> Vec<String> {
        let fits = |(id, peer): &(&String, &Peer)| shares(peer) && peer.connected() && !peer.gated() && !self.session.locks.held(id);
        self.peers.iter().filter(fits).map(|(id, _)| id.clone()).collect()
    }

    pub(in crate::hub) fn clipboard_changed(&mut self) {
        if crate::clipboard::lent() {
            return;
        }
        self.shared.turn += 1;
        // Sem a quem enviar nem se lê o que se copiou.
        if self.sharers().is_empty() && self.screen_sessions().is_empty() {
            return;
        }
        let (events, turn) = (self.events.clone(), self.shared.turn);
        tokio::spawn(async move {
            let _ = events.send(Event::Fresh(turn, read::fresh().await));
        });
    }

    /// Copiou-se outra coisa enquanto se lia esta: já não segue, ou passava por cima da nova.
    pub(in crate::hub) fn fresh_copy(&mut self, turn: u64, fresh: Fresh) {
        // Nem o que o agente colou entretanto para escrever por um celular, que não é uma cópia.
        if turn != self.shared.turn || crate::clipboard::lent() {
            return;
        }
        let mut nodes = self.sharers();
        match fresh {
            Fresh::Text(text) if !self.shared.echoes(text_mark(&text), None) => {
                told("texto", nodes.len());
                for id in &nodes {
                    // Copiou-se agora: segue mesmo que lá já tenha estado, porque pode já não estar.
                    self.peers.get_mut(id).unwrap().clip.text.clear();
                    self.offer_clipboard(id, text.clone());
                }
            }
            // O que veio de um nó já foi dado por ele a quem de direito.
            Fresh::Files(paths) if !paths.iter().all(|path| path.starts_with(store::base(&self.dir))) => {
                self.shared.came.clear();
                nodes.retain(|id| {
                    let peer = &self.peers[id];
                    peer.node.clipboard_files && peer.greeting.as_ref().and_then(|greeting| greeting.takes_files) != Some(false)
                });
                told("ficheiros", nodes.len());
                nodes.iter().for_each(|id| self.clip_news(id, News::Local(paths.clone())));
            }
            Fresh::Picture(png, mark) => {
                let old = self.screen_sessions().into_iter().filter(|id| !nodes.contains(id)).collect::<Vec<_>>();
                // A que veio de um nó já foi dada por ele; a um antigo que está a ver só chega por aqui.
                if self.shared.echoes(mark, sides(&png)) {
                    nodes.clear();
                }
                nodes.extend(old);
                nodes.retain(|id| self.peers.get(id).is_some_and(image::takes));
                told("imagem", nodes.len());
                nodes.iter().for_each(|id| self.picture(id, image::Picture::Local(png.clone(), mark)));
            }
            // O que lá estiver deixou de ser o que está aqui: o que chegar volta a valer.
            Fresh::Kept => {
                self.shared.came.clear();
                for peer in self.peers.values_mut().filter(|peer| shares(peer)) {
                    peer.clip.text.clear();
                }
            }
            Fresh::Text(_) | Fresh::Files(_) => {}
        }
    }
}

/// Uma linha por cópia, sem o conteúdo nem nomes: sem ela não se sabia se alguma se perdia.
fn told(kind: &str, nodes: usize) {
    if nodes > 0 {
        eprintln!("cópia nova aqui: {kind}, para {nodes} {}", if nodes == 1 { "nó" } else { "nós" });
    }
}
