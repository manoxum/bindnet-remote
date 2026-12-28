//! Imagem, som e controle por UDP (QUIC), ao lado de um canal TCP já autenticado: um pacote
//! perdido não atrasa o que vem atrás. Sem resposta por UDP, tudo continua pelo TCP.
#[cfg(test)]
mod bench;
mod side;
mod socket;
#[cfg(test)]
mod tests;
mod upgrade;

#[cfg(test)]
use bindnet_p2p::near::session;
pub use bindnet_p2p::near::session::Session;
pub use upgrade::{Ends, Inbox, Upgrade, plain, serve};
