//! Desbloquear com o PIN escrito em quem controla: desenho e ameaças em `docs/SoT/lock-view.md`. Aqui só há a parte pura.
//! Quem controla pede, o ajudante oferece, vai o PIN cifrado e volta o resultado, sempre dos mesmos tamanhos: o
//! agente, que é o adversário, não fica a saber o PIN nem quantos algarismos tem.
mod ask;
mod attempt;
mod attempts;
mod desk;
mod outcome;
mod pin;
mod ready;
mod request;

pub use ask::{Waiting, ask};
pub use attempt::{Attempted, Stage, attempt};
pub use attempts::{ATTEMPTS_SIZE, Attempts, LIMIT, STREAK};
pub use desk::{Desk, Heard, Keeper};
pub use outcome::Outcome;
pub use pin::Pin;
pub use ready::{Answer, Ready};
pub use request::{REQUEST_SIZE, Request};

use std::time::Duration;

use ring::aead::Nonce;

use crate::identity::PublicKey;

const VERSION: u8 = 1;
// O primeiro byte de cada mensagem, a seguir aos da visão de um UAC.
const OFFER: u8 = 8;
const ASK: u8 = 9;
const REPLY: u8 = 10; // a 11 é a de `request`
const TAG: usize = 16;
const OFFER_BODY: usize = 3 + 32 + 32;
const ASK_HEAD: usize = 2 + 32 + 32;
const ASK_BODY: usize = ASK_HEAD + pin::SIZE + TAG;

/// Marca, versão, tentativas que restam (0: não há mais), identidade, chave da vez e assinatura.
pub const OFFER_SIZE: usize = OFFER_BODY + 64;
/// Marca, versão, identidade, chave da vez, PIN cifrado e assinatura.
pub const ASK_SIZE: usize = ASK_BODY + 64;
/// Marca, versão e o resultado cifrado.
pub const REPLY_SIZE: usize = 2 + 1 + TAG;

/// Quem controla pede outra oferta já com o PIN escrito, e por isso é curta: um PIN guardado pelo agente não desbloqueia mais tarde.
pub const OFFER_LIFE: Duration = Duration::from_secs(10);
/// Sem resposta até aqui, não se sabe se desbloqueou.
pub const REPLY_LIFE: Duration = Duration::from_secs(20);

const OFFERED: &str = "unlock offer";
const ASKED: &str = "unlock ask";
const KEYS: &[u8] = b"bindnet-uac unlock 1 ";

/// Cada chave cifra uma só mensagem: o número nunca se repete.
fn nonce() -> Nonce {
    Nonce::assume_unique_for_key([0; 12])
}

/// Os 32 octetos a partir de `from`; quem chama já conferiu o tamanho.
fn part(message: &[u8], from: usize) -> Option<PublicKey> {
    message.get(from..from + 32)?.try_into().ok()
}
