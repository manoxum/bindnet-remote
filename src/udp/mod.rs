//! Imagem, som e controle por UDP (QUIC), ao lado de um canal TCP já autenticado: um pacote
//! perdido não atrasa o que vem atrás. Sem resposta por UDP, tudo continua pelo TCP.
#[cfg(test)]
mod bench;
mod drip;
mod gestures;
mod offer;
mod pictures;
mod run;
pub mod session;
mod socket;
mod sound;
#[cfg(test)]
mod tests;
mod upgrade;

pub use session::Session;
pub use upgrade::{Ends, Inbox, Upgrade, plain, serve};
