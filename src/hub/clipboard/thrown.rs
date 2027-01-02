//! O que se manda a um nó por gesto: largado na borda, ou levado a atravessar.
use std::path::PathBuf;

use tokio::sync::oneshot;

use super::super::{Hub, Peer};
use super::incoming::REFUSED;
use super::outgoing::send;
use super::{Whole, first_name, incoming};
use crate::dropzone::Spot;
use crate::hub::peer::Task;
use crate::ipc::{Tell, tell};

impl Hub {
    /// Envia a um nó o que foi largado na borda dele, se o interruptor e a versão o deixarem.
    pub fn throw_files(&mut self, node: &str, paths: Vec<PathBuf>) {
        let fits = |peer: &&mut Peer| peer.takes_drops() && peer.node.clipboard_files;
        if let Some(peer) = self.peers.get_mut(node).filter(fits) {
            drop(throw(peer, paths, None, true));
        }
    }

    /// Passa a `node` um lote que chegou inteiro de `from`. Só se apaga daqui depois de seguir todo; se não
    /// seguir, fica nas Transferências.
    pub(in crate::hub) fn forward_files(&mut self, from: &str, node: &str, whole: Whole, carried: Option<u32>) {
        let ready = whole.lay();
        let peer = self.peers.get_mut(node).filter(|peer| peer.takes_drops() && peer.node.clipboard_files);
        let sent = ready.zip(peer).map(|(paths, peer)| throw(peer, paths, carried, true));
        let (private, from, events) = (self.dir.clone(), from.to_string(), self.events.clone());
        tokio::spawn(async move {
            // Cancelado ou sem ligação, o canal fecha sem resposta.
            if let Some(sent) = sent
                && sent.await.is_ok()
            {
                return whole.discard();
            }
            eprintln!("largar na borda: os ficheiros não seguiram para o outro computador; ficam neste");
            incoming::keep_at(whole, private, from, Spot::default(), events);
        });
    }

    /// O mesmo, para lá esperar pelo arrasto que vai atravessar, com o número que o `CARRY` repete.
    /// `false`: não se pode.
    pub(in crate::hub) fn carry_files(&mut self, node: &str, paths: Vec<PathBuf>, batch: u32) -> bool {
        let fits = |peer: &&mut Peer| peer.takes_carries() && peer.node.clipboard_files;
        let Some(peer) = self.peers.get_mut(node).filter(fits) else { return false };
        // Por referência não há arrasto que o mostre: confirma-se.
        let confirm = peer.takes_ghost();
        drop(throw(peer, paths, Some(batch), confirm));
        true
    }
}

/// Um envio explícito: repete-se se a pessoa largar outra vez, e não mexe na área de transferência. O que
/// devolve só responde se tudo seguiu.
pub fn throw(peer: &mut Peer, paths: Vec<PathBuf>, carried: Option<u32>, confirm: bool) -> oneshot::Receiver<()> {
    let (done, sent) = oneshot::channel();
    let (sender, links, turn) = (peer.sender.clone(), peer.links.clone(), peer.clip.turn.clone());
    let node = peer.node.id.clone();
    peer.clip.thrown.push(Task::spawn(async move {
        let _turn = turn.lock().await;
        let (name, items) = (first_name(&paths), paths.len());
        let told = |error: String, size| tell(&Tell::Dropped { node: &node, sent: true, error, path: String::new(), name: name.clone(), items, size });
        match send(&sender, &links, paths, (true, carried)).await {
            Ok((count, size)) => {
                eprintln!("largar na borda: {count} ficheiros e pastas enviados");
                let _ = done.send(());
                // Levado a atravessar, quem o mostra é o programa onde se largar.
                if confirm {
                    told(String::new(), size);
                }
            }
            Err(problem) => {
                if problem.to_string() == REFUSED {
                    tell(&Tell::Refused { node: &node });
                } else {
                    told(problem.to_string(), 0);
                }
                eprintln!("largar na borda: os ficheiros não seguiram: {problem:#}");
            }
        }
    }));
    sent
}
