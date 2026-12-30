use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::{Mutex, watch};

mod act;
mod backend;
mod ending;
mod entrance;

use super::Extension;
use super::capture::explain;
use super::mutter::{self, End, route};
use super::session::{pipewire_path, saved_token};
use crate::input::Source;
use backend::Backend;

/// Este computador visto por quem o controla: uma sessão do sistema, aberta só enquanto há
/// quem a possa usar.
pub struct Host {
    pub(super) dir: PathBuf,
    /// Nunca se espera pelo sistema com isto preso: a imagem e o rato dependem dele.
    now: watch::Sender<Option<(bool, Arc<Backend>)>>,
    pub(super) monitors: Arc<Mutex<HashMap<String, Arc<Extension>>>>,
    /// Nós cujo monitor extra a pessoa parou ou revogou: só volta com uma sessão nova.
    pub(super) halted: Arc<std::sync::Mutex<HashMap<String, End>>>,
    /// Porque é que não há sessão, quando foi o sistema que a tirou ou não a deu.
    ended: watch::Sender<Option<End>>,
}

/// O sistema pode não responder a um fecho; ninguém fica à espera disso.
const CLOSING: Duration = Duration::from_secs(10);

impl Host {
    pub fn new(dir: PathBuf) -> Host {
        route::remember(&dir);
        Host { dir, now: watch::channel(None).0, monitors: Arc::default(), halted: Arc::default(), ended: watch::channel(None).0 }
    }

    /// Não se abre só para perguntar: autorizado na instalação ou já antes. Depois de revogar,
    /// a pergunta também espera por quem se ligue.
    pub fn allowed(&self, screen: bool) -> bool {
        route::silent() || route::withdrawn() || saved_token(&self.dir, screen).exists()
    }

    pub async fn open(&self, screen: bool) -> Result<()> {
        if self.now.borrow().as_ref().is_some_and(|(with_screen, _)| *with_screen == screen) {
            return Ok(());
        }
        self.close();
        let desktop = Backend::open(&self.dir, screen).await.map_err(|problem| {
            if mutter::inhibited(&problem) {
                self.ended.send_replace(Some(End::Locked));
            }
            anyhow::anyhow!(explain(&problem))
        })?;
        let desktop = Arc::new(desktop);
        self.now.send_replace(Some((screen, desktop.clone())));
        self.supervise(&desktop);
        Ok(())
    }

    /// Ninguém está cá dentro: a seta volta a ser a da pessoa.
    pub fn left(&self) {
        crate::appwindow::linux::pointer(false);
    }

    pub fn close(&self) {
        self.left();
        self.ended.send_replace(None);
        if let Some((_, desktop)) = self.now.send_replace(None) {
            tokio::spawn(async move { tokio::time::timeout(CLOSING, desktop.close()).await.is_ok() });
        }
    }

    fn desktop(&self) -> Result<Arc<Backend>> {
        Ok(self.now.borrow().as_ref().context("a permissão do sistema ainda não foi dada")?.1.clone())
    }

    /// Fica à espera de a sessão abrir, o que pode depender de uma resposta da pessoa.
    pub async fn opened(&self) {
        let _ = self.now.subscribe().wait_for(Option::is_some).await;
    }

    /// O ecrã partilhado, que o PipeWire entrega pela ligação `keep`.
    pub async fn screen(&self) -> Result<Source> {
        self.opened().await;
        let desktop = self.desktop()?;
        let shared = desktop.shared().context("a partilha do ecrã não foi autorizada")?;
        let keep = desktop.pipewire().await?;
        // Num ecrã parado o PipeWire cala-se: repete-se a última imagem para quem chega.
        let element = format!("pipewiresrc {} do-timestamp=true keepalive-time=500", pipewire_path(&keep, shared.node));
        Ok(Source { element, width: shared.width, height: shared.height, keep })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Act;

    /// Com a pergunta do sistema por responder, os gestos perdem-se em vez de ficarem em fila, e
    /// a imagem espera sem prender mais nada.
    #[tokio::test(start_paused = true)]
    async fn an_unanswered_question_blocks_nobody() {
        let host = Host::new("/nonexistent".into());
        let wait = Duration::from_secs(1);
        assert!(tokio::time::timeout(wait, host.screen()).await.is_err());
        assert!(tokio::time::timeout(wait, host.act(Act::Motion(1.0, 1.0))).await.is_ok_and(|done| done.is_err()));
        host.close();
    }
}
