//! Ler o que se acabou de copiar aqui, à parte do fio do rato e do teclado.
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::sleep;

use super::super::image;
use super::{Fresh, MAX_PUSHED};
use crate::clipboard::files::{self, Copied, room, scan};
use crate::clipboard::secret;

/// O programa que copiou ainda pode ter a área de transferência trancada: volta a tentar-se.
const TRIES: [u64; 3] = [0, 400, 1200];

/// Lê o que se acabou de copiar.
pub(super) async fn fresh() -> Fresh {
    for (turn, wait) in TRIES.into_iter().enumerate() {
        sleep(Duration::from_millis(wait)).await;
        let found = match files::read_any().await {
            Some(Copied::Text(text)) => Some(Fresh::Text(text)),
            Some(Copied::Files(paths)) => Some(light(paths).await.map_or(Fresh::Kept, Fresh::Files)),
            other => match image::local().await {
                Some(image::Picture::Local(png, mark)) => Some(Fresh::Picture(png, mark)),
                // Respondeu duas vezes que é outra coisa: não vale abrir mais programas.
                _ if other.is_some() && turn > 0 => break,
                _ => None,
            },
        };
        // Depois de ler: uma senha copiada entretanto também conta. Só segue por gesto de quem a copiou.
        if secret().await {
            eprintln!("cópia nova aqui: marcada como secreta, não segue sozinha");
            return Fresh::Kept;
        }
        if let Some(found) = found {
            return found;
        }
    }
    eprintln!("cópia nova aqui: vazia, grande demais ou de um tipo que não passa");
    Fresh::Kept
}

/// Uma pasta enorme copiada aqui não enche a rede nem o disco dos outros.
async fn light(paths: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
    let listed = paths.clone();
    let found = tokio::task::spawn_blocking(move || scan::scan(&listed)).await.ok()?.ok()?;
    if room::total(&found.entries) > MAX_PUSHED {
        eprintln!("cópia nova aqui: ficheiros grandes, seguem ao passar a borda");
        return None;
    }
    Some(paths)
}
