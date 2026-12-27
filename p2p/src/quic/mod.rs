//! As ligações QUIC: quem está do outro lado e como se porta cada uma.
pub mod bond;
pub mod keys;
pub mod rhythm;
pub mod stream;
pub mod transport;

#[cfg(test)]
mod cost;
#[cfg(test)]
mod guarantees;
