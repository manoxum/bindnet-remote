//! A câmara e o micro de um celular como dispositivos deste computador. Existem enquanto a
//! pessoa os tiver ligados no celular, e nada fica gravado.
mod camera;
mod feed;
#[cfg(target_os = "linux")]
mod microphone;
#[cfg(target_os = "linux")]
mod reserve;
pub mod support;
#[cfg(all(test, target_os = "linux"))]
mod tests;

use anyhow::{Result, bail};

use crate::wire::cards::{DeviceInfo, Piece};

pub const CAMERA: &str = "camera";
pub const MICROPHONE: &str = "microphone";

/// O que se apresenta ao sistema.
pub struct Card {
    pub device: String,
    /// Sempre o mesmo para um celular: os programas lembram-se do que foi escolhido.
    pub id: String,
    /// O nome do celular.
    pub name: String,
}

impl Card {
    fn node(&self) -> String {
        format!("bindnet.{}.{}", self.device, plain(&self.id))
    }

    fn title(&self) -> String {
        format!("{} (Bindnet)", plain(&self.name))
    }
}

/// Um nome vindo de fora não pode acrescentar propriedades.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() && !['"', '\\'].contains(c)).collect()
}

/// Um dispositivo aberto; sai do sistema ao ser largado.
pub enum Running {
    Camera(camera::Camera),
    #[cfg(target_os = "linux")]
    Microphone(microphone::Microphone),
}

impl Running {
    pub async fn start(card: &Card, info: &DeviceInfo) -> Result<Running> {
        match card.device.as_str() {
            CAMERA => Ok(Running::Camera(camera::Camera::start(card, info).await?)),
            #[cfg(target_os = "linux")]
            MICROPHONE => Ok(Running::Microphone(microphone::Microphone::start(card)?)),
            _ => bail!("Neste sistema ainda não se pode usar o microfone do celular."),
        }
    }

    /// Entrega uma imagem ou um pacote de som; volta quando já entrou no descodificador.
    pub async fn push(&mut self, piece: &Piece<'_>) -> Result<()> {
        match self {
            Running::Camera(camera) => camera.push(piece).await,
            #[cfg(target_os = "linux")]
            Running::Microphone(microphone) => microphone.push(piece).await,
        }
    }

    /// Por onde os programas o veem (ver `support::Way`).
    pub fn method(&self) -> &'static str {
        match self {
            Running::Camera(camera) => camera.method(),
            #[cfg(target_os = "linux")]
            Running::Microphone(_) => "pipewire",
        }
    }
}
