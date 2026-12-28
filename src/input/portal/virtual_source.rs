//! De onde vem o monitor virtual: do portal ScreenCast ou, com a autorização, direto do Mutter.
use std::path::Path;

use anyhow::{Context, Result};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, Session};

use super::mutter::{Cast, Watch};
use crate::input::Keep;

pub enum VirtualSource {
    Portal(Screencast, Session<Screencast>),
    Direct(Box<Cast>),
}

impl VirtualSource {
    pub async fn direct() -> Result<VirtualSource> {
        Ok(VirtualSource::Direct(Box::new(Cast::virtual_screen().await?)))
    }

    pub async fn portal() -> Result<VirtualSource> {
        let portal = Screencast::new().await?;
        let session = portal.create_session(Default::default()).await?;
        Ok(VirtualSource::Portal(portal, session))
    }

    /// Cria o monitor e devolve o nó do PipeWire, com quem vigia o fim dele quando é direto do
    /// Mutter. O portal pergunta, se ainda não tem resposta.
    pub async fn start(&mut self, dir: &Path) -> Result<(u32, Option<Watch>)> {
        let (portal, session) = match self {
            VirtualSource::Direct(cast) => {
                let closed = cast.session.receive_signal("Closed").await?;
                cast.session.call::<_, _, ()>("Start", &()).await?;
                return Ok((cast.node().await?, Some(Watch::over(vec![closed]))));
            }
            VirtualSource::Portal(portal, session) => (portal, session),
        };
        let saved = dir.join("remote-extension.token");
        let token = std::fs::read_to_string(&saved).ok();
        let sources = SelectSourcesOptions::default()
            .set_sources(ashpd::enumflags2::BitFlags::from(SourceType::Virtual))
            .set_cursor_mode(CursorMode::Embedded)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_restore_token(token.as_deref())
            .set_multiple(false);
        portal.select_sources(session, sources).await?.response().context("o sistema não aceita monitores virtuais")?;
        let granted = portal.start(session, None, Default::default()).await?.response().context("o monitor extra não foi autorizado")?;
        if let Some(token) = granted.restore_token() {
            crate::files::write_private(&saved, token.as_bytes())?;
        }
        Ok((granted.streams().first().context("o sistema não criou o monitor extra")?.pipe_wire_node_id(), None))
    }

    /// Ligação ao PipeWire própria do portal; direto do Mutter vale a da pessoa.
    pub async fn remote(&self) -> Result<Keep> {
        match self {
            VirtualSource::Portal(portal, session) => Ok(Some(portal.open_pipe_wire_remote(session, Default::default()).await?)),
            VirtualSource::Direct(_) => Ok(None),
        }
    }

    pub async fn close(self) {
        match self {
            VirtualSource::Portal(_, session) => drop(session.close().await),
            VirtualSource::Direct(cast) => drop(cast.session.call::<_, _, ()>("Stop", &()).await),
        }
    }
}
