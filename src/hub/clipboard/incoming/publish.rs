//! O lote inteiro passa para a área de transferência deste computador.
use std::path::PathBuf;

use tokio::task::JoinHandle;

use crate::clipboard::files::manifest::Entry;
use crate::clipboard::files::{self, Copied, store};

/// Um lote que chegou inteiro.
pub struct Whole {
    pub batch: u32,
    pub(super) root: PathBuf,
    pub(super) entries: Vec<Entry>,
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
