//! Desenho e ameaças em `docs/SoT/uac-control.md`. Aqui só há a parte pura: mensagens, chaves,
//! assinaturas, repetições e quando se pode injetar. Tudo o que chega passou por um programa na
//! conta da pessoa, que é o adversário.
mod controller;
mod gesture;
mod helper;
mod identity;
mod policy;

pub use controller::Signer;
pub use gesture::{Gesture, Key};
pub use helper::{GRACE, Helper, MAX_CONTROLLERS, SESSION_LIFE};
pub use identity::{Identity, PublicKey, fingerprint, parse_key};
pub use policy::{Desktop, may_inject};

/// Onde o ajudante atende o agente da pessoa.
pub const PIPE: &str = r"\\.\pipe\bindnet-uac";
/// Os tamanhos fixos das duas mensagens.
pub const CHALLENGE_SIZE: usize = 1 + 16;
pub const GESTURE_SIZE: usize = 1 + 16 + 8 + gesture::SIZE + 64;

pub(crate) const CHALLENGE: u8 = 1;
pub(crate) const GESTURE: u8 = 2;

/// Porque se recusou. Sem pormenores do que vinha: vai para o registo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Malformed,
    Signature,
    Session,
    Repeated,
    TooSoon,
    Expired,
    Closed,
}
