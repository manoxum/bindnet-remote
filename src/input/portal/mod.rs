//! Linux: portais do sistema (GNOME, KDE e outros com InputCapture e RemoteDesktop). Não
//! pedem root nem acesso aos dispositivos; é o próprio sistema que pergunta à pessoa. No GNOME,
//! quem autorizou na instalação vai direto ao compositor (`mutter`).
mod capture;
mod extension;
mod feed;
mod host;
mod identity;
mod idle;
mod layout;
mod mirror;
mod monitors;
mod mutter;
mod screens;
mod session;
mod virtual_source;

pub use capture::capture;
pub use extension::Extension;
pub use host::Host;
pub use identity::identify;
pub use idle::Idle;
pub use layout::apply as apply_layout;
pub use layout::notice as layout_notice;
pub use screens::{monitors, screen_size};

/// Captar uma só janela sem perguntar: só com a autorização dada na instalação.
pub fn window_capture_allowed() -> bool {
    mutter::route::direct()
}

/// O nó do PipeWire de uma janela, e o que o mantém vivo.
pub async fn window_cast(id: u64) -> anyhow::Result<(u32, Box<dyn std::any::Any + Send>)> {
    let mut cast = mutter::Cast::window(id).await?;
    let node = cast.node().await?;
    Ok((node, Box::new(cast)))
}
