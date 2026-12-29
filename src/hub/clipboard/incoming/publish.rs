//! O lote inteiro passa para a área de transferência deste computador.
use std::path::PathBuf;

use tokio::task::JoinHandle;

use crate::clipboard::files::manifest::Entry;
use crate::clipboard::files::{self, Copied, downloads, store};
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
    /// Acaba de pôr o lote no disco e diz a pasta dele e o que arrastar.
    pub fn tops(self) -> Option<(PathBuf, Vec<PathBuf>)> {
        let tops = store::complete(&self.root, &self.entries).ok()?;
        Some((self.root, tops))
    }
}

/// Um lote largado na borda vai para as Transferências, sem tocar no que está copiado; um largado
/// por referência vai para a pasta apontada, se a houver.
pub async fn keep(whole: Whole, private: PathBuf, node: String, spot: Option<PathBuf>) {
    let Whole { root, entries, .. } = whole;
    let spot = match spot {
        Some(spot) => Some(spot),
        None => downloads::folder(&private).await,
    };
    let Some(into) = spot else {
        store::remove(root);
        return tell(&Tell::Dropped { node: &node, sent: false, error: "não há pasta de Transferências".into(), path: String::new() });
    };
    let path = into.display().to_string();
    let error = match tokio::task::spawn_blocking(move || downloads::save(&root, &entries, &into)).await {
        Ok(Ok(saved)) => {
            eprintln!("largar na borda: {} ficheiros e pastas guardados", saved.len());
            String::new()
        }
        Ok(Err(problem)) => {
            eprintln!("largar na borda: não foi possível guardar: {problem}");
            problem.to_string()
        }
        Err(_) => return,
    };
    tell(&Tell::Dropped { node: &node, sent: false, error, path });
}

/// Põe o lote na área de transferência, se entretanto a pessoa não copiou outra coisa.
pub async fn publish(whole: Whole, before: JoinHandle<Option<Copied>>) {
    let Whole { root, entries, .. } = whole;
    let made = root.clone();
    let Ok(Ok(tops)) = tokio::task::spawn_blocking(move || store::complete(&made, &entries)).await else { return store::remove(root) };
    // Sem ter lido o que lá estava não se sabe se mudou: não se passa por cima.
    let Ok(Some(before)) = before.await else { return store::remove(root) };
    if files::read_any().await != Some(before) {
        return store::remove(root);
    }
    files::write(&tops).await;
    eprintln!("área de transferência: {} ficheiros e pastas recebidos", tops.len());
    let _ = tokio::task::spawn_blocking(move || store::prune(&root)).await;
}
