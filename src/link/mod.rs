//! Canais até outro nó: prioridades de envio, medição e escolha.
#[cfg(test)]
mod bench;
mod channel;
mod direct;
#[cfg(test)]
mod failover_tests;
mod health;
pub mod media;
#[cfg(test)]
mod media_tests;
mod meter;
mod queue;
#[cfg(test)]
pub mod road;
mod route;
mod set;

pub use channel::{Link, Medium};
pub use direct::Progress;
pub use health::record::{open as record_into, picture as record_picture};
pub use media::{Media, Rules, Session};
pub use meter::Carry;
pub use queue::Frame;
pub use route::Route;
pub use set::Set;
