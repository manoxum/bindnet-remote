//! Ligar: trocar as duas identidades por um caminho em que não se confia. Quem controla compromete-se antes de
//! ver o que o Windows diz; do que os dois disseram sai um código de 8 algarismos, que a pessoa escreve na
//! janela elevada. Quem estivesse no meio só tem uma tentativa, e acerta uma vez em cem milhões.
//! Conta como tentativa cada vez que se começa, e não só cada código errado: quem está no meio fica a saber o
//! código antes de o revelar, e podia recomeçar às escondidas até calhar o que queria. Do lado de quem controla,
//! `Enrol::start` só depois de um gesto da pessoa, e nunca sozinho.
use std::time::{Duration, Instant};

use ring::digest::{Context, SHA256};
use ring::rand::{SecureRandom, SystemRandom};

use crate::Refused;
use crate::identity::PublicKey;

const COMMIT: &[u8] = b"bindnet-uac view commit 1\0";
const CODE: &[u8] = b"bindnet-uac view code 1\0";

/// O que o Windows responde e o que quem controla revela: a identidade e um número ao acaso.
pub const REPLY_SIZE: usize = 32 + 32;
pub const REVEAL_SIZE: usize = 32 + 32;

const TRIES: u32 = 3;
const WAIT: Duration = Duration::from_secs(60);

/// As vezes que o Windows já começou: ao fim de três, espera-se um minuto.
#[derive(Default)]
pub struct Tries {
    used: u32,
    last: Option<Instant>,
}

impl Tries {
    fn take(&mut self, now: Instant) -> Result<(), Refused> {
        if self.used >= TRIES {
            if self.last.is_some_and(|last| now.duration_since(last) < WAIT) {
                return Err(Refused::TooSoon);
            }
            self.used = 0;
        }
        (self.used, self.last) = (self.used + 1, Some(now));
        Ok(())
    }
}

/// Quem controla, à espera da resposta do Windows.
pub struct Enrol {
    revealed: [u8; REVEAL_SIZE],
}

impl Enrol {
    /// O compromisso é a primeira mensagem.
    pub fn start(own: &PublicKey) -> Option<(Self, [u8; 32])> {
        let revealed = said(own)?;
        Some((Self { revealed }, hash(COMMIT, &[&revealed])))
    }

    /// O que revelar, o código a mostrar e a identidade do ajudante, a fixar só depois de a pessoa confirmar.
    /// Gasta-se: outra resposta obriga a recomeçar.
    pub fn reveal(self, reply: &[u8]) -> Result<([u8; REVEAL_SIZE], String, PublicKey), Refused> {
        let reply: [u8; REPLY_SIZE] = reply.try_into().map_err(|_| Refused::Malformed)?;
        Ok((self.revealed, code(&self.revealed, &reply), identity(&reply)))
    }
}

/// O processo elevado do Windows, com o compromisso recebido.
pub struct Asked {
    commitment: [u8; 32],
    reply: [u8; REPLY_SIZE],
}

/// Já se sabe o código; falta a pessoa escrevê-lo.
pub struct Opened {
    code: String,
    controller: PublicKey,
}

impl Asked {
    pub fn answer(helper: &PublicKey, commitment: &[u8], tries: &mut Tries, now: Instant) -> Result<(Self, [u8; REPLY_SIZE]), Refused> {
        let commitment = commitment.try_into().map_err(|_| Refused::Malformed)?;
        tries.take(now)?;
        let reply = said(helper).ok_or(Refused::Closed)?;
        Ok((Self { commitment, reply }, reply))
    }

    /// Gasta-se: um compromisso só se abre uma vez.
    pub fn open(self, revealed: &[u8]) -> Result<Opened, Refused> {
        let revealed: [u8; REVEAL_SIZE] = revealed.try_into().map_err(|_| Refused::Malformed)?;
        if hash(COMMIT, &[&revealed]) != self.commitment {
            return Err(Refused::Signature);
        }
        Ok(Opened { code: code(&revealed, &self.reply), controller: identity(&revealed) })
    }
}

impl Opened {
    /// A chave a autorizar, se o código escrito bater certo. Errado, recomeça-se do princípio.
    pub fn confirm(self, typed: &str) -> Option<PublicKey> {
        let typed: String = typed.chars().filter(|one| !one.is_whitespace()).collect();
        (typed == self.code).then_some(self.controller)
    }
}

fn said(own: &PublicKey) -> Option<[u8; 64]> {
    let mut all = [0; 64];
    all[..32].copy_from_slice(own);
    SystemRandom::new().fill(&mut all[32..]).ok()?;
    Some(all)
}

fn identity(said: &[u8; 64]) -> PublicKey {
    let mut key = [0; 32];
    key.copy_from_slice(&said[..32]);
    key
}

/// Sempre primeiro quem controla: trocar os papéis dá outro código.
fn code(controller: &[u8; 64], helper: &[u8; 64]) -> String {
    let hash = hash(CODE, &[controller, helper]);
    let number = hash[..8].iter().fold(0u64, |all, byte| all << 8 | u64::from(*byte));
    format!("{:08}", number % 100_000_000)
}

fn hash(domain: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut all = Context::new(&SHA256);
    all.update(domain);
    parts.iter().for_each(|part| all.update(part));
    let mut out = [0; 32];
    out.copy_from_slice(all.finish().as_ref());
    out
}
