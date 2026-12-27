//! Canais até outro nó: prioridades de envio, medição e escolha.
#[cfg(test)]
mod bench;
mod channel;
#[cfg(test)]
mod failover_tests;
mod health;
mod queue;
#[cfg(test)]
pub mod road;
mod route;
mod set;

pub use channel::{Link, Medium};
pub use route::Route;
pub use set::Set;
