//! Avisa quando a área de transferência daqui muda, seja qual for o programa que copiou: uma captura
//! de ecrã não passa pela borda nem muda o foco da janela. No macOS ainda não há imagens.
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Há programas que escrevem em várias vezes: espera-se que sossegue.
const SETTLE: Duration = Duration::from_millis(300);

/// Um aviso por cópia já assente.
pub fn start(changed: UnboundedSender<()>) {
    let (raw, mut signals) = unbounded_channel::<()>();
    #[cfg(target_os = "linux")]
    tokio::spawn(linux::run(raw));
    #[cfg(windows)]
    tokio::spawn(windows::run(raw));
    #[cfg(not(any(target_os = "linux", windows)))]
    drop(raw);
    tokio::spawn(async move {
        while signals.recv().await.is_some() {
            while tokio::time::timeout(SETTLE, signals.recv()).await.is_ok_and(|more| more.is_some()) {}
            if changed.send(()).is_err() {
                return;
            }
        }
    });
}
