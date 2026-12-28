//! Ficheiros em blocos confirmados: mudam de canal a meio e nunca tapam o controle.
mod disk;
mod pace;
mod receiver;
mod sender;
#[cfg(test)]
mod tests;

pub use pace::Pace;
pub use receiver::{Receiver, Target};
pub use sender::{Lost, Sender};
