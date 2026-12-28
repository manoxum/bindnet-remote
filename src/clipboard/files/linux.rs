//! No GNOME os ficheiros copiados vão como `text/uri-list`.
use std::path::PathBuf;

use super::{Copied, uris};
use crate::clipboard::linux::{get, put, targets};

const LIST: &str = "text/uri-list";

pub async fn read_any() -> Option<Copied> {
    // Sem resposta não se sabe o que lá está; sem nada copiado a lista vem vazia.
    let offered = String::from_utf8_lossy(&targets().await?).into_owned();
    if offered.lines().any(|line| line == LIST) {
        // Um endereço que não é de um ficheiro daqui deixa passar o texto, como antes.
        let paths = get(LIST).await.map(|data| uris::read(&data)).unwrap_or_default();
        if !paths.is_empty() {
            return Some(Copied::Files(paths));
        }
    }
    Some(crate::clipboard::read().await.map_or(Copied::Other(offered), Copied::Text))
}

pub async fn write(paths: &[PathBuf]) {
    put("clipboard", LIST, uris::write(paths).as_bytes()).await;
}
