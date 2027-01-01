//! O som deste computador nos outros nós e o deles aqui.
mod aside;
#[cfg(all(test, not(target_os = "macos")))]
mod bench;
mod card;
#[cfg(not(target_os = "macos"))]
mod encode;
pub mod group;
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) mod mac;
pub mod outputs;
mod player;
#[cfg(not(target_os = "macos"))]
mod rtp;
#[cfg(not(target_os = "macos"))]
mod system;
#[cfg(windows)]
pub(crate) mod win;

/// Som à espera de sair: mais do que isto já se ouvia fora do tempo.
const BACKLOG: usize = 256 << 10;

pub use aside::aside;
pub use card::{Card, hear, name_of};
pub use outputs::{Found, Output};
pub use player::Player;
