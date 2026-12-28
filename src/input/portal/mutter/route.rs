//! Portais ou via direta. A via direta só vale com o ficheiro que o instalador escreve depois de
//! a pessoa autorizar (apagá-lo revoga) e só no GNOME.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// O mesmo nome que o instalador escreve (`internal/gnome` do programa de computador).
pub const CONSENT: &str = "gnome-direct-access";
/// Quanto demora uma revogação a fechar o que está aberto.
const CHECK: Duration = Duration::from_secs(2);

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static FAILED: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicBool = AtomicBool::new(false);

/// A pasta do programa, onde a autorização fica.
pub fn remember(folder: &Path) {
    let _ = FOLDER.set(folder.to_path_buf());
}

fn choose(consent: bool, desktop: &str) -> bool {
    consent && desktop.split(':').any(|name| name.eq_ignore_ascii_case("GNOME"))
}

fn allowed_in(folder: &Path, desktop: &str) -> bool {
    choose(folder.join(CONSENT).is_file(), desktop)
}

/// Tenta-se a via direta? Pergunta-se de cada vez: a autorização pode ter sido retirada.
pub fn direct() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let allowed = FOLDER.get().is_some_and(|folder| allowed_in(folder, &desktop));
    if allowed {
        SEEN.store(true, Relaxed);
    }
    allowed
}

/// A autorização valeu desde que o agente arrancou e já não vale.
pub fn withdrawn() -> bool {
    SEEN.load(Relaxed) && !direct()
}

/// Abrir não vai perguntar nada à pessoa.
pub fn silent() -> bool {
    direct() && !FAILED.load(Relaxed)
}

pub fn failed(what: &str, problem: &anyhow::Error) {
    FAILED.store(true, Relaxed);
    eprintln!("a via direta do GNOME falhou em {what}; usam-se os portais: {problem:#}");
}

/// Espera até a autorização deixar de valer.
pub async fn revoked() {
    while direct() {
        tokio::time::sleep(CHECK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_gnome_with_consent_goes_direct() {
        assert!(choose(true, "GNOME") && choose(true, "ubuntu:GNOME"));
        assert!(!choose(false, "GNOME"));
        for desktop in ["", "KDE", "XFCE", "GNOME-Classic-like"] {
            assert!(!choose(true, desktop), "{desktop}");
        }
    }

    #[test]
    fn removing_the_file_revokes() {
        let folder = std::env::temp_dir().join(format!("bindnet-consent-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!allowed_in(&folder, "GNOME"));
        std::fs::write(folder.join(CONSENT), "").unwrap();
        assert!(allowed_in(&folder, "GNOME"));
        std::fs::remove_file(folder.join(CONSENT)).unwrap();
        assert!(!allowed_in(&folder, "GNOME"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
