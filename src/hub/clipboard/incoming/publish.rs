//! O lote inteiro passa para a área de transferência deste computador.
use std::path::PathBuf;

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use super::super::first_name;
use crate::clipboard::files::manifest::Entry;
use crate::clipboard::files::{self, downloads, room, store};
use crate::dropzone::Spot;
use crate::hub::Event;
use crate::hub::clipboard::reply::{Seen, seen};
use crate::ipc::{Tell, tell};

/// Um lote que chegou inteiro.
pub struct Whole {
    pub batch: u32,
    pub dropped: bool,
    pub carried: bool,
    pub(super) root: PathBuf,
    pub(super) entries: Vec<Entry>,
}

impl Whole {
    /// Não se vai usar: não fica a ocupar o disco.
    pub fn discard(self) {
        store::remove(self.root);
    }

    /// Acaba de pôr o lote no disco e diz o que enviar; o lote continua de quem o tem.
    pub fn lay(&self) -> Option<Vec<PathBuf>> {
        store::complete(&self.root, &self.entries).ok()
    }

    /// Acaba de pôr o lote no disco e diz a pasta dele e o que arrastar.
    pub fn tops(self) -> Option<(PathBuf, Vec<PathBuf>)> {
        let tops = self.lay()?;
        Some((self.root, tops))
    }
}

/// Guarda o lote onde se largou; em cima de uma aplicação, guarda e pede ao centro que o arraste.
pub fn keep_at(whole: Whole, private: PathBuf, node: String, spot: Spot, events: UnboundedSender<Event>) {
    tokio::spawn(async move {
        let (folder, aim) = match spot {
            Spot::Folder(folder) => (folder, None),
            Spot::App(aim) => (None, Some(aim)),
        };
        let paths = keep(whole, private, node.clone(), folder).await;
        if let Some(aim) = aim {
            let _ = events.send(Event::Deliver(Some((node, aim, paths))));
        }
    });
}

/// Um lote largado na borda vai para as Transferências, sem tocar no que está copiado; um largado
/// por referência vai para a pasta apontada, se a houver.
async fn keep(whole: Whole, private: PathBuf, node: String, spot: Option<PathBuf>) -> Vec<PathBuf> {
    let Whole { root, entries, .. } = whole;
    let spot = match spot {
        Some(spot) => Some(spot),
        None => downloads::folder(&private).await,
    };
    let Some(into) = spot else {
        store::remove(root);
        let error = "não há pasta de Transferências".into();
        tell(&Tell::Dropped { node: &node, sent: false, error, path: String::new(), name: String::new(), items: 0, size: 0 });
        return vec![];
    };
    let path = into.display().to_string();
    let size = room::total(&entries);
    let mut kept = vec![];
    let error = match tokio::task::spawn_blocking(move || downloads::save(&root, &entries, &into)).await {
        Ok(Ok(saved)) => {
            eprintln!("largar na borda: {} ficheiros e pastas guardados", saved.len());
            kept = saved;
            String::new()
        }
        Ok(Err(problem)) => {
            eprintln!("largar na borda: não foi possível guardar: {problem}");
            problem.to_string()
        }
        Err(_) => return kept,
    };
    let (name, items) = (first_name(&kept), kept.len());
    tell(&Tell::Dropped { node: &node, sent: false, error, path, name, items, size });
    kept
}

/// Põe o lote na área de transferência, se entretanto a pessoa não copiou outra coisa. `true`: pôs.
pub async fn publish(whole: Whole, before: JoinHandle<Seen>) -> bool {
    let dropped = |root| {
        store::remove(root);
        false
    };
    let Whole { root, entries, .. } = whole;
    let made = root.clone();
    let Ok(Ok(tops)) = tokio::task::spawn_blocking(move || store::complete(&made, &entries)).await else { return dropped(root) };
    // Sem ter lido o que lá estava não se sabe se mudou: não se passa por cima.
    let Ok(before @ (Some(_), _)) = before.await else { return dropped(root) };
    if seen().await != before {
        return dropped(root);
    }
    files::write(&tops).await;
    eprintln!("área de transferência: {} ficheiros e pastas recebidos", tops.len());
    let _ = tokio::task::spawn_blocking(move || store::prune(&root)).await;
    true
}
