//! Avisa quando a área de transferência daqui muda, seja qual for o programa que copiou: uma captura
//! de ecrã não passa pela borda nem muda o foco da janela. No macOS ainda não há imagens.
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Há programas que escrevem em várias vezes: espera-se que sossegue.
const SETTLE: Duration = Duration::from_millis(300);

/// Liga-se e desliga-se conforme há sessões; nos ensaios, sem a quem avisar, fica desligado.
#[derive(Default)]
pub struct Watcher {
    changed: Option<UnboundedSender<()>>,
    task: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn tell(&mut self, changed: UnboundedSender<()>) {
        self.changed = Some(changed);
    }

    pub fn set(&mut self, wanted: bool) {
        if !wanted {
            self.task.take().inspect(JoinHandle::abort);
        } else if self.task.is_none() {
            self.task = self.changed.clone().map(|changed| tokio::spawn(run(changed)));
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// Um aviso por cópia já assente. Parada a tarefa, o programa que vigia morre com ela.
async fn run(changed: UnboundedSender<()>) {
    let (raw, mut signals) = unbounded_channel::<()>();
    #[cfg(target_os = "linux")]
    let source = linux::run(raw);
    #[cfg(windows)]
    let source = windows::run(raw);
    #[cfg(not(any(target_os = "linux", windows)))]
    let source = async move { drop(raw) };
    let settled = async {
        while signals.recv().await.is_some() {
            while tokio::time::timeout(SETTLE, signals.recv()).await.is_ok_and(|more| more.is_some()) {}
            if changed.send(()).is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = settled => {}
        () = async { source.await; std::future::pending().await } => {}
    }
}
