//! O que mantém o monitor virtual: quem o lê (sem isso desaparece) e a captura da sua imagem.
use std::time::Duration;

use anyhow::Result;
use tokio::process::Child;
use tokio::time::sleep;

use super::layout;
use super::mirror::{self, Mirror};
use super::session::pipewire_path;
use crate::input::Keep;
use crate::input::span::Wanted;
use crate::screen;

/// Tempo para o GNOME acabar de desmontar o que se fechou.
pub const CLOSED: Duration = Duration::from_millis(150);

pub struct Feed {
    pub size: (u32, u32),
    /// Nome do monitor no sistema.
    pub name: String,
    pub mirror: Mirror,
    /// Lê o monitor virtual e deita fora: é o que o mantém aberto.
    pub keeper: Child,
}

impl Feed {
    /// O monitor virtual só existe quando alguém o lê, e a sua própria captura não entrega
    /// imagem quando só o ponteiro se mexe: por isso capta-se também como um monitor normal.
    pub async fn open(node: u32, remote: Keep, (width, height): (u32, u32), wanted: &Wanted) -> Result<Feed> {
        let before = mirror::virtual_monitors().await?;
        // Antes de o criar: a partir daqui há um monitor deste programa que ainda não saiu.
        layout::claim().await;
        let line = format!("pipewiresrc {} ! video/x-raw,width={width},height={height} ! fakesink sync=false", pipewire_path(&remote, node));
        let keeper = screen::launch(&line, remote)?;
        for attempt in 0..40 {
            sleep(Duration::from_millis(100)).await;
            let now = mirror::virtual_monitors().await?;
            // O novo; ao mudar de tamanho o monitor já existia e é o único.
            let found = now.iter().find(|name| !before.contains(name)).or_else(|| now.first().filter(|_| attempt > 10 && now.len() == 1));
            if let Some(name) = found {
                arrange(name, wanted).await;
                let mirror = Mirror::open(name).await?;
                return Ok(Feed { size: (width, height), name: name.clone(), mirror, keeper });
            }
        }
        anyhow::bail!("o monitor virtual não apareceu")
    }

    /// O monitor ainda existe e há quem o leia?
    pub async fn alive(&mut self) -> bool {
        matches!(self.keeper.try_wait(), Ok(None)) && self.mirror.alive() && mirror::virtual_monitors().await.is_ok_and(|all| all.contains(&self.name))
    }

    /// Retira o monitor. Primeiro a captura, depois quem o mantém: ao contrário, o GNOME ficava
    /// a gravar um monitor que já não existe. A partir daqui não se mexe mais nos ecrãs.
    pub async fn close(self) {
        layout::spoil().await;
        layout::jumps::publish(&self.name, vec![]);
        self.mirror.close().await;
        sleep(CLOSED).await;
        drop(self.keeper);
        sleep(CLOSED).await;
    }
}

pub async fn arrange(name: &str, wanted: &Wanted) {
    if let Err(problem) = layout::beside(name, wanted).await {
        eprintln!("o monitor extra ficou onde o sistema o pôs: {problem:#}");
    }
}
