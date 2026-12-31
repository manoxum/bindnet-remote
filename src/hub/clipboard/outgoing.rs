//! Envia a seleção de ficheiros a um nó: primeiro a lista, depois cada ficheiro, pelos blocos de
//! sempre, que cedem a vez ao controle.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow, ensure};

use tokio::sync::mpsc::UnboundedSender;

use super::super::Event;
use super::super::peer::{Peer, Task};
use super::News;
use super::incoming::REFUSED;
use crate::bulk::Sender;
use crate::clipboard::files::manifest::{MAX_ENTRIES, MAX_LIST};
use crate::clipboard::files::{room, scan, store};
use crate::ipc::{Tell, tell};
use crate::link::Set;
use crate::wire::messages::{Clip, encode};

/// A seleção que está a caminho ou já lá chegou; uma falha esquece-a, para se tentar de novo.
pub type Sent = Arc<Mutex<Option<u64>>>;

pub type Warned = Arc<AtomicBool>;

/// Uma recusa por aviso: cada passagem da borda volta a tentar.
fn warns(warned: &AtomicBool, problem: &str) -> bool {
    problem == REFUSED && !warned.swap(true, Ordering::Relaxed)
}

/// Lê o tamanho e a data do que se copiou, longe do fio do rato e do teclado.
pub fn look(events: &UnboundedSender<Event>, node: &str, paths: Vec<PathBuf>) {
    if paths.len() > MAX_ENTRIES {
        return eprintln!("a área de transferência de ficheiros não seguiu: mais de {MAX_ENTRIES} coisas copiadas");
    }
    let (events, node) = (events.clone(), node.to_string());
    tokio::task::spawn_blocking(move || {
        let mark = mark(&paths);
        let _ = events.send(Event::Clip { node, news: News::Marked(paths, mark) });
    });
}

/// `true`: passou a seguir.
pub fn offer(peer: &mut Peer, dir: &Path, paths: Vec<PathBuf>, mark: u64) -> bool {
    let takes = peer.connected() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.copies_files);
    // O que veio dele não lhe volta.
    let theirs = store::of_node(dir, &peer.node.id);
    if !takes || paths.iter().all(|path| path.starts_with(&theirs)) {
        return false;
    }
    if *peer.clip.sent.lock().unwrap() == Some(mark) {
        return false;
    }
    let sent: Sent = Arc::new(Mutex::new(Some(mark)));
    peer.clip.sent = sent.clone();
    peer.clip.text.clear();
    let (sender, links) = (peer.sender.clone(), peer.links.clone());
    // Largar a anterior primeiro: cancela o envio dela.
    peer.clip.sending = None;
    let (warned, node) = (peer.clip.warned.clone(), peer.node.id.clone());
    peer.clip.sending = Some(Task::spawn(async move {
        match send(&sender, &links, paths, (false, None)).await {
            Ok((count, _)) => {
                warned.store(false, Ordering::Relaxed);
                eprintln!("área de transferência: {count} ficheiros e pastas enviados");
            }
            Err(problem) => {
                if warns(&warned, &problem.to_string()) {
                    tell(&Tell::Refused { node: &node });
                }
                eprintln!("a área de transferência de ficheiros não seguiu: {problem:#}");
                *sent.lock().unwrap() = None;
            }
        }
    }));
    true
}

/// Um envio explícito: repete-se se a pessoa largar outra vez, e não mexe na área de transferência.
pub fn throw(peer: &mut Peer, paths: Vec<PathBuf>, carried: Option<u32>, confirm: bool) {
    let (sender, links, turn) = (peer.sender.clone(), peer.links.clone(), peer.clip.turn.clone());
    let node = peer.node.id.clone();
    peer.clip.thrown.push(Task::spawn(async move {
        let _turn = turn.lock().await;
        let (name, items) = (super::first_name(&paths), paths.len());
        let told = |error: String, size| tell(&Tell::Dropped { node: &node, sent: true, error, path: String::new(), name: name.clone(), items, size });
        match send(&sender, &links, paths, (true, carried)).await {
            Ok((count, size)) => {
                eprintln!("largar na borda: {count} ficheiros e pastas enviados");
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
}

/// Os caminhos copiados, com o tamanho e a data de cada um.
fn mark(paths: &[PathBuf]) -> u64 {
    let mut hash = DefaultHasher::new();
    for path in paths {
        let data = path.symlink_metadata().ok();
        (path, data.as_ref().map(|data| data.len()), data.and_then(|data| data.modified().ok())).hash(&mut hash);
    }
    hash.finish()
}

async fn send(sender: &Sender, links: &Set, paths: Vec<PathBuf>, (dropped, carry): (bool, Option<u32>)) -> Result<(usize, u64)> {
    let found = tokio::task::spawn_blocking(move || scan::scan(&paths)).await?.map_err(|problem| anyhow!(problem))?;
    ensure!(room::total(&found.entries) <= room::limit(links), "pelo canal que há agora os ficheiros passam do limite");
    let list = encode(&found.entries);
    let size = list.len() as u64;
    ensure!(size <= MAX_LIST, "a lista de ficheiros é grande demais");
    let (batch, carried) = match carry {
        Some(batch) => (batch, true),
        None => (getrandom::u32().map_err(|problem| anyhow!("{problem}"))?, false),
    };
    sender.send_part(&mut Cursor::new(list), Clip { batch, entry: 0, dropped, carried, image: false }, size).await?;
    for (at, (entry, source)) in found.entries.iter().zip(&found.sources).enumerate() {
        if entry.size > 0 {
            let mut file = scan::open(source, entry.size).await.with_context(|| format!("não se leu o ficheiro {} da lista", at + 1))?;
            sender.send_part(&mut file, Clip { batch, entry: at as u32 + 1, dropped, carried, image: false }, entry.size).await?;
        }
    }
    Ok((found.entries.len(), room::total(&found.entries)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_told_once() {
        let warned = AtomicBool::new(false);
        assert!(!warns(&warned, "a ligação perdeu-se"));
        assert!(warns(&warned, REFUSED) && !warns(&warned, REFUSED));
    }
}
