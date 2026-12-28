//! Linux: portais do sistema (GNOME, KDE e outros com InputCapture e RemoteDesktop). Não
//! pedem root nem acesso aos dispositivos; é o próprio sistema que pergunta à pessoa.
mod capture;
mod entrance;
mod extension;
mod feed;
mod host;
mod identity;
mod idle;
mod layout;
mod mirror;
mod monitors;
mod screens;
mod session;

pub use capture::capture;
pub use extension::Extension;
pub use host::Host;
pub use identity::identify;
pub use idle::Idle;
pub use layout::apply as apply_layout;
pub use screens::{monitors, screen_size};
