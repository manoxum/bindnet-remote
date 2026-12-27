//! Monitor extra: o sistema cria um monitor virtual, que fica vivo enquanto houver sessão de ecrã
//! externo (mesmo sem ninguém a ver) e tem o tamanho que quem lê a imagem pedir. Retirá-lo é o que
//! impede de voltar a arrumar os ecrãs, por isso não se retira quando o nó sai.
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, Session};
use tokio::sync::Mutex;
use tokio::time::sleep;

use super::Host;
use super::feed::{CLOSED, Feed, arrange};
use super::layout;
use super::mirror::convert;
use crate::input::Source;
use crate::input::span::Wanted;

pub struct Extension {
    portal: Screencast,
    session: Option<Session<Screencast>>,
    node: u32,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    feed: Option<Feed>,
    /// Onde o monitor deve ficar; sem célula nem lado decide o sistema.
    wanted: Wanted,
}

impl Host {
    /// O monitor extra de um nó: cria-se uma vez e fica até a sessão dele acabar.
    pub async fn extension(&self, node: &str, wanted: Wanted) -> Result<Arc<Extension>> {
        let mut monitors = self.monitors.lock().await;
        let monitor = match monitors.get(node) {
            Some(monitor) => monitor.clone(),
            None => {
                let opened = Arc::new(Extension::open(&self.dir).await?);
                monitors.insert(node.to_string(), opened.clone());
                opened
            }
        };
        monitor.place(wanted).await;
        Ok(monitor)
    }

    /// Retira os monitores dos nós que já não têm sessão de ecrã externo.
    pub async fn keep_monitors(&self, nodes: &[String]) {
        self.monitors.lock().await.retain(|node, _| nodes.contains(node));
    }
}

impl Extension {
    pub async fn open(dir: &Path) -> Result<Extension> {
        // O anterior pode ainda estar a fechar, ou ir começar agora.
        sleep(CLOSED).await;
        drop(layout::turn().await);
        let portal = Screencast::new().await?;
        let session = portal.create_session(Default::default()).await?;
        // Guardado desde já: se o resto falhar, a sessão fecha-se ao ser largada.
        let mut extension = Extension { portal, session: Some(session), node: 0, state: Mutex::default() };
        let saved = dir.join("remote-extension.token");
        let token = std::fs::read_to_string(&saved).ok();
        let session = extension.session.as_ref().context("sem sessão")?;
        let sources = SelectSourcesOptions::default()
            .set_sources(ashpd::enumflags2::BitFlags::from(SourceType::Virtual))
            .set_cursor_mode(CursorMode::Embedded)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_restore_token(token.as_deref())
            .set_multiple(false);
        extension.portal.select_sources(session, sources).await?.response().context("o sistema não aceita monitores virtuais")?;
        let granted = extension.portal.start(session, None, Default::default()).await?.response().context("o monitor extra não foi autorizado")?;
        if let Some(token) = granted.restore_token() {
            crate::files::write_private(&saved, token.as_bytes())?;
        }
        extension.node = granted.streams().first().context("o sistema não criou o monitor extra")?.pipe_wire_node_id();
        Ok(extension)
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
        let usable = match state.feed.as_mut() {
            Some(feed) => feed.size == (width, height) && feed.alive().await,
            None => false,
        };
        if !usable {
            if let Some(old) = state.feed.take() {
                let _turn = layout::turn().await;
                old.close().await;
            }
            match Feed::open(self.node, self.remote().await?, (width, height), &state.wanted).await {
                Ok(opened) => state.feed = Some(opened),
                // Sem a API do GNOME envia-se o próprio monitor virtual.
                Err(problem) => {
                    layout::spoil().await;
                    eprintln!("o ponteiro pode não se ver no monitor extra: {problem:#}");
                }
            }
        }
        let (path, keep) = match state.feed.as_ref() {
            Some(feed) => (format!("path={}", feed.mirror.node), None),
            None => (format!("fd=3 path={}", self.node), Some(self.remote().await?)),
        };
        let size = format!("width={width},height={height}");
        let element = format!("pipewiresrc {path} do-timestamp=true keepalive-time=500 ! {}", convert(&size, keep.is_none()).await);
        Ok(Source { element, width: width.into(), height: height.into(), keep })
    }

    async fn remote(&self) -> Result<std::os::fd::OwnedFd> {
        let session = self.session.as_ref().context("o monitor extra foi fechado")?;
        Ok(self.portal.open_pipe_wire_remote(session, Default::default()).await?)
    }
}

impl Drop for Extension {
    fn drop(&mut self) {
        let (session, feed) = (self.session.take(), self.state.get_mut().feed.take());
        tokio::spawn(async move {
            let _turn = layout::turn().await;
            if let Some(feed) = feed {
                feed.close().await;
            }
            if let Some(session) = session {
                let _ = session.close().await;
            }
            sleep(CLOSED).await;
        });
    }
}
