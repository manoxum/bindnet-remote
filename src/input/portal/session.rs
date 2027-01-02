//! Sessão RemoteDesktop: injetar e, se o acordo o permitir, partilhar o ecrã. O sistema
//! pergunta uma vez; o testemunho guardado evita perguntar de novo.
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ashpd::desktop::remote_desktop::{Axis, DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, Session};

use crate::input::Keep;

/// Ecrã partilhado: nó do PipeWire e tamanho em píxeis lógicos.
#[derive(Clone, Copy, Debug)]
pub struct Shared {
    pub node: u32,
    pub width: f64,
    pub height: f64,
}

/// O que se pede à sessão, venha ela de onde vier. Botões e teclas em códigos evdev.
#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    Motion(f64, f64),
    Button(i32, bool),
    Key(i32, bool),
    Keysym(i32, bool),
    /// Passos de roda: eixo 0 vertical, 1 horizontal.
    Steps(i32, i32),
    /// Deslocamento contínuo.
    Scroll(f64, f64),
    /// Posição no ecrã partilhado, em píxeis lógicos.
    Point(f64, f64),
}

/// Na ligação da pessoa vê-se tudo: se o nó morreu, o WirePlumber ligava a captura à fonte por
/// omissão, que pode ser a câmara. Sem espaços, porque a linha se parte por eles.
const ONLY_THIS_NODE: &str = "stream-properties=props,node.dont-fallback=(string)true,node.dont-reconnect=(string)true";

/// Onde o `pipewiresrc` vai buscar o nó: pela ligação do portal (descritor 3, que só vê o que foi
/// autorizado) ou pela da pessoa, e então só esse nó.
pub fn pipewire_path(remote: &Keep, node: u32) -> String {
    match remote {
        Some(_) => format!("fd=3 path={node}"),
        None => format!("path={node} {ONLY_THIS_NODE}"),
    }
}

fn state(down: bool) -> KeyState {
    if down { KeyState::Pressed } else { KeyState::Released }
}

pub struct Desktop {
    pub portal: RemoteDesktop,
    pub session: Session<RemoteDesktop>,
    pub shared: Option<Shared>,
}

pub fn saved_token(dir: &Path, screen: bool) -> PathBuf {
    dir.join(if screen { "remote-screen.token" } else { "remote-input.token" })
}

impl Desktop {
    pub async fn open(dir: &Path, screen: bool) -> Result<Desktop> {
        let saved = saved_token(dir, screen);
        let token = std::fs::read_to_string(&saved).ok();
        let portal = RemoteDesktop::new().await?;
        let session = portal.create_session(Default::default()).await?;
        let devices = SelectDevicesOptions::default()
            .set_devices(DeviceType::Keyboard | DeviceType::Pointer)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_restore_token(token.as_deref());
        portal.select_devices(&session, devices).await?.response()?;
        if screen {
            let sources = SelectSourcesOptions::default()
                .set_sources(ashpd::enumflags2::BitFlags::from(SourceType::Monitor))
                .set_cursor_mode(CursorMode::Embedded)
                .set_multiple(false);
            Screencast::new().await?.select_sources(&session, sources).await?.response()?;
        }
        let granted = portal.start(&session, None, Default::default()).await?.response()?;
        // O diálogo deixa partilhar sem dar o rato e o teclado; isso não se guarda.
        ensure!(
            granted.devices().contains(DeviceType::Keyboard | DeviceType::Pointer),
            "falta ativar «Permitir interação remota» no pedido do sistema. Carregue em «Retomar», no programa Bindnet, para ele aparecer outra vez."
        );
        if let Some(token) = granted.restore_token() {
            crate::files::write_private(&saved, token.as_bytes())?;
        }
        let shared = granted.streams().first().map(|stream| {
            let (width, height) = stream.size().unwrap_or((1920, 1080));
            Shared { node: stream.pipe_wire_node_id(), width: width.into(), height: height.into() }
        });
        Ok(Desktop { portal, session, shared })
    }

    pub async fn send(&self, gesture: Gesture) -> Result<()> {
        let (portal, session) = (&self.portal, &self.session);
        match gesture {
            Gesture::Motion(dx, dy) => portal.notify_pointer_motion(session, dx, dy, Default::default()).await?,
            Gesture::Button(code, down) => portal.notify_pointer_button(session, code, state(down), Default::default()).await?,
            Gesture::Key(code, down) => portal.notify_keyboard_keycode(session, code, state(down), Default::default()).await?,
            Gesture::Keysym(symbol, down) => portal.notify_keyboard_keysym(session, symbol, state(down), Default::default()).await?,
            Gesture::Steps(axis, steps) => {
                let axis = if axis == 0 { Axis::Vertical } else { Axis::Horizontal };
                portal.notify_pointer_axis_discrete(session, axis, steps, Default::default()).await?;
            }
            Gesture::Scroll(dx, dy) => portal.notify_pointer_axis(session, dx, dy, Default::default()).await?,
            Gesture::Point(x, y) => {
                let shared = self.shared.context("a partilha do ecrã não foi autorizada")?;
                portal.notify_pointer_motion_absolute(session, shared.node, x, y, Default::default()).await?;
            }
        }
        Ok(())
    }

    /// Ligação ao PipeWire que só vê o ecrã partilhado.
    pub async fn pipewire(&self) -> Result<OwnedFd> {
        Ok(Screencast::new().await?.open_pipe_wire_remote(&self.session, Default::default()).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_portal_a_dead_node_never_falls_back() {
        assert_eq!(pipewire_path(&None, 42), "path=42 stream-properties=props,node.dont-fallback=(string)true,node.dont-reconnect=(string)true");
        let socket = std::os::unix::net::UnixStream::pair().unwrap().0;
        assert_eq!(pipewire_path(&Some(socket.into()), 42), "fd=3 path=42");
    }
}
