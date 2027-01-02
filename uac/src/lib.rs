//! Desenho e ameaças em `docs/SoT/uac-control.md`. Aqui só há a parte pura: mensagens, chaves,
//! assinaturas, repetições e quando se pode injetar. Tudo o que chega passou por um programa na
//! conta da pessoa, que é o adversário.
mod controller;
mod gesture;
mod grant;
mod held;
mod helper;
mod identity;
pub mod lock;
mod mode;
mod policy;
mod retire;
pub mod view;

pub use controller::Signer;
pub use gesture::{Aim, Gesture, Key, refuses};
pub use grant::Grant;
pub use held::{Held, SILENCE};
pub use helper::{Helper, MAX_CONTROLLERS, signed_by};
pub use identity::{Identity, PublicKey, fingerprint, parse_key};
pub use mode::Mode;
pub use policy::{Asking, Desktop};
pub use retire::{RETIRE_SIZE, Taken, retire, retired};

/// Onde o ajudante atende o agente da pessoa.
pub const PIPE: &str = r"\\.\pipe\bindnet-uac";
pub const WINDOW_PIPE: &str = r"\\.\pipe\bindnet-uac-window";
/// Onde oferece a visão de um UAC.
pub const VIEW_PIPE: &str = r"\\.\pipe\bindnet-uac-view";
/// Onde o processo elevado espera por quem quer ver.
pub const ENROL_PIPE: &str = r"\\.\pipe\bindnet-uac-enrol";
/// Onde o serviço aceita que se retire, e só isso, uma autorização.
pub const RETIRE_PIPE: &str = r"\\.\pipe\bindnet-uac-retire";
pub const LOCK_PIPE: &str = r"\\.\pipe\bindnet-uac-lock";
/// Onde recebe o PIN escrito em quem projeta.
pub const UNLOCK_PIPE: &str = r"\\.\pipe\bindnet-uac-unlock";
/// Os tamanhos fixos das duas mensagens.
pub const CHALLENGE_SIZE: usize = 1 + 16;
/// Marca, sessão, fluxo, número, gesto e assinatura.
pub const GESTURE_SIZE: usize = 1 + 16 + 8 + 8 + gesture::SIZE + 64;

pub(crate) const GESTURE: u8 = 2;

/// Porque se recusou. Sem pormenores do que vinha: vai para o registo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Malformed,
    Signature,
    /// O ajudante não é o que se fixou ao ligar: não se mostra nada, nem se oferece aceitar o novo.
    Identity,
    Session,
    /// Autorizado, mas outro já controla esta sessão.
    Busy,
    /// Um gesto que esta sessão não aceita.
    Mode,
    Repeated,
    /// Falta um gesto antes deste: escolher quais entregar compunha outra coisa. Recomeça-se.
    Gap,
    TooSoon,
    Expired,
    Closed,
}
