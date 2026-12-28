//! Monitor extra: o sistema cria um monitor virtual, que fica vivo enquanto houver sessão de ecrã
//! externo (mesmo sem ninguém a ver) e tem o tamanho que quem lê a imagem pedir. Retirá-lo é o que
//! impede de voltar a arrumar os ecrãs, por isso não se retira quando o nó sai.
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use tokio::sync::Mutex;
use tokio::time::sleep;

use super::feed::{CLOSED, Feed, arrange};
use super::layout;
use super::mirror::convert;
use super::mutter::{self, End, Watch, route};
use super::session::pipewire_path;
use super::virtual_source::VirtualSource;
use crate::input::span::Wanted;
use crate::input::{Keep, Source};

pub struct Extension {
    node: u32,
    /// Só na via direta: o sistema fechou o monitor ou a autorização foi retirada.
    watch: Option<Watch>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    origin: Option<VirtualSource>,
    feed: Option<Feed>,
    /// Onde o monitor deve ficar; sem célula nem lado decide o sistema.
    wanted: Wanted,
}

impl Extension {
    pub async fn open(dir: &Path) -> Result<Extension> {
        // O anterior pode ainda estar a fechar, ou ir começar agora.
        sleep(CLOSED).await;
        drop(layout::turn().await);
        if route::direct() {
            match Extension::negotiate(dir, VirtualSource::direct().await).await {
                Ok(extension) => return Ok(extension),
                Err(problem) if mutter::inhibited(&problem) => return Err(problem),
                Err(problem) => route::failed("o monitor extra", &problem),
            }
        }
        Extension::negotiate(dir, VirtualSource::portal().await).await
    }

    async fn negotiate(dir: &Path, origin: Result<VirtualSource>) -> Result<Extension> {
        // Guardado desde já: se o resto falhar, a sessão fecha-se ao ser largada.
        let state = State { origin: Some(origin?), ..State::default() };
        let mut extension = Extension { node: 0, watch: None, state: Mutex::new(state) };
        (extension.node, extension.watch) = extension.state.get_mut().origin.as_mut().context("sem sessão")?.start(dir).await?;
        Ok(extension)
    }

    /// Como acabou sem o agente pedir; `None` se não há o que vigiar ou foi largado antes.
    pub fn ending(&self) -> impl Future<Output = Option<End>> + Send + use<> {
        let ending = self.watch.as_ref().map(Watch::ending);
        async move { ending?.await }
    }

    /// Fecha já, mesmo que ainda haja quem a tenha na mão.
    pub async fn retire(&self) {
        let mut state = self.state.lock().await;
        dismantle(state.origin.take(), state.feed.take()).await;
    }

    /// A célula da grelha mudou: muda o monitor que já existe.
    pub async fn place(&self, wanted: Wanted) {
        let mut state = self.state.lock().await;
        state.wanted = wanted;
        if let Some(feed) = &state.feed {
            arrange(&feed.name, &state.wanted).await;
        }
    }

    /// A imagem do monitor; o tamanho pedido aqui é o que o monitor passa a ter.
    pub async fn source(self: &Arc<Self>, width: u32, height: u32) -> Result<Source> {
        // À parte: um pedido novo cancela este, e um monitor a meio de abrir ficava por registar.
        let this = self.clone();
        tokio::spawn(async move { this.ensure(width, height).await }).await?
    }

    async fn ensure(&self, width: u32, height: u32) -> Result<Source> {
        let mut state = self.state.lock().await;
        // Depois de fechado, o número do nó pode já ser de outra coisa.
        ensure!(state.origin.is_some(), "o monitor extra foi fechado");
        let usable = match state.feed.as_mut() {
            Some(feed) => feed.size == (width, height) && feed.alive().await,
            None => false,
        };
        if !usable {
            if let Some(old) = state.feed.take() {
                let _turn = layout::turn().await;
                old.close().await;
            }
            match Feed::open(self.node, state.remote().await?, (width, height), &state.wanted).await {
                Ok(opened) => state.feed = Some(opened),
                // Sem a API do GNOME envia-se o próprio monitor virtual.
                Err(problem) => {
                    layout::spoil().await;
                    eprintln!("o ponteiro pode não se ver no monitor extra: {problem:#}");
                }
            }
        }
        let (path, keep, mirrored) = match state.feed.as_ref() {
            Some(feed) => (pipewire_path(&None, feed.mirror.node), None, true),
            None => {
                let keep = state.remote().await?;
                (pipewire_path(&keep, self.node), keep, false)
            }
        };
        let size = format!("width={width},height={height}");
        let element = format!("pipewiresrc {path} do-timestamp=true keepalive-time=500 ! {}", convert(&size, mirrored).await);
        Ok(Source { element, width: width.into(), height: height.into(), keep })
    }
}

impl State {
    async fn remote(&self) -> Result<Keep> {
        self.origin.as_ref().context("o monitor extra foi fechado")?.remote().await
    }
}

/// Primeiro a captura e só depois a origem do monitor.
async fn dismantle(origin: Option<VirtualSource>, feed: Option<Feed>) {
    let _turn = layout::turn().await;
    if let Some(feed) = feed {
        feed.close().await;
    }
    if let Some(origin) = origin {
        origin.close().await;
    }
    sleep(CLOSED).await;
}

impl Drop for Extension {
    fn drop(&mut self) {
        let state = self.state.get_mut();
        let (origin, feed) = (state.origin.take(), state.feed.take());
        // Já fechado não há nada a fazer.
        if origin.is_some() || feed.is_some() {
            tokio::spawn(dismantle(origin, feed));
        }
    }
}
