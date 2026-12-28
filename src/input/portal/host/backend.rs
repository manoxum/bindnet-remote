//! A sessão que injeta e partilha o ecrã: direta do Mutter, se autorizada, ou dos portais.
use std::path::Path;

use anyhow::Result;

use super::super::mutter::{self, End, desktop, route};
use super::super::session::{Desktop, Gesture, Shared};
use crate::input::Keep;

pub enum Backend {
    Portal(Desktop),
    Direct(Box<desktop::Desktop>),
}

impl Backend {
    pub async fn open(dir: &Path, screen: bool) -> Result<Backend> {
        if route::direct() {
            match desktop::Desktop::open(screen).await {
                Ok(direct) => return Ok(Backend::Direct(Box::new(direct))),
                // Com o ecrã bloqueado os portais também não abrem, e perguntavam.
                Err(problem) if mutter::inhibited(&problem) => return Err(problem),
                Err(problem) => route::failed("o controle", &problem),
            }
        }
        Ok(Backend::Portal(Desktop::open(dir, screen).await?))
    }

    pub fn shared(&self) -> Option<Shared> {
        match self {
            Backend::Portal(desktop) => desktop.shared,
            Backend::Direct(desktop) => desktop.shared,
        }
    }

    /// Ligação ao PipeWire própria dos portais; direto do Mutter vale a da pessoa.
    pub async fn pipewire(&self) -> Result<Keep> {
        match self {
            Backend::Portal(desktop) => Ok(Some(desktop.pipewire().await?)),
            Backend::Direct(_) => Ok(None),
        }
    }

    /// Só a via direta se vigia: o portal dá uma ligação própria, que não vê mais nada.
    pub fn ending(&self) -> Option<impl Future<Output = Option<End>> + Send + use<>> {
        match self {
            Backend::Portal(_) => None,
            Backend::Direct(desktop) => Some(desktop.ending()),
        }
    }

    pub async fn send(&self, gesture: Gesture) -> Result<()> {
        match self {
            Backend::Portal(desktop) => desktop.send(gesture).await,
            Backend::Direct(desktop) => desktop.send(gesture).await,
        }
    }

    pub async fn close(&self) {
        match self {
            Backend::Portal(desktop) => drop(desktop.session.close().await),
            Backend::Direct(desktop) => desktop.close().await,
        }
    }
}
