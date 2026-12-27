//! macOS: eventos do Quartz para capturar e injetar. Precisa da autorização «Acessibilidade»,
//! e «Gravação do ecrã» para mostrar a imagem; sem elas diz-se o que falta e não se faz nada.
//! As regras não dependem do sistema e são ensaiadas em qualquer um.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod rules;

#[cfg(target_os = "macos")]
mod awake;
#[cfg(target_os = "macos")]
mod capture;
#[cfg(target_os = "macos")]
pub mod displays;
#[cfg(target_os = "macos")]
mod events;
#[cfg(target_os = "macos")]
mod gestures;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod idle;
#[cfg(target_os = "macos")]
pub mod permit;
#[cfg(target_os = "macos")]
mod tap;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(target_os = "macos")]
pub use {
    super::single::{Extension, apply_layout},
    capture::capture,
    displays::{monitors, screen_size},
    host::Host,
    idle::Idle,
};
