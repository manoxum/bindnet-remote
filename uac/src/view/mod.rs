//! Ver um UAC dentro da projeção: desenho e ameaças em `docs/SoT/uac-view.md`. Aqui há as chaves, a
//! apresentação, a cifra, a imagem e quando conta um clique; captar e mostrar é de cada sistema. O agente só transporta, e é ele o adversário.
mod answer;
mod channel;
mod enrol;
pub(crate) mod keys;
mod offer;
mod picture;
mod talk;
mod tries;
mod viewer;

pub use answer::{Act, Desk, Reply};
pub use channel::{Channel, MAX_PIECE, MAX_REPLY, VIEW_SILENCE};
pub use enrol::{Asked, Enrol, Opened, REPLY_SIZE, REVEAL_SIZE};
pub use offer::Offer;
pub use picture::{Board, Look, MAX_SIDE, Picture, Prompt, Seen, Watch, covers, over, refused, whole};
pub use talk::{Count, Stage, Talk};
pub use tries::{TRIES_SIZE, Tries};
pub use viewer::view;

use ring::rand::{SecureRandom, SystemRandom};

use crate::identity::PublicKey;
use crate::{Mode, Refused};

const VERSION: u8 = 1;
const KEYS: &[u8] = b"bindnet-uac view 1 ";
// O primeiro byte de cada mensagem; do 1 ao 4 são os desafios e os gestos, e do 8 ao 10 o PIN (`lock`).
const OFFER: u8 = 5;
const ANSWER: u8 = 6;
const SEALED: u8 = 7;

const BODY: usize = 3 + 16 + 32 + 32;
/// O tamanho fixo da oferta e da resposta.
pub const HELLO_SIZE: usize = BODY + 64;

/// A sessão de uma visão, igual por fora a um desafio de UAC. É própria: o dos gestos da borda muda quando se perde um.
pub fn challenge() -> Option<[u8; crate::CHALLENGE_SIZE]> {
    let mut all = [Mode::Prompt.mark(); crate::CHALLENGE_SIZE];
    SystemRandom::new().fill(&mut all[1..]).ok()?;
    Some(all)
}

/// O que cada lado diz de si, antes da assinatura.
struct Hello {
    session: [u8; 16],
    identity: PublicKey,
    ephemeral: [u8; 32],
}

impl Hello {
    fn write(&self, mark: u8) -> Vec<u8> {
        let mut body = vec![mark, VERSION, Mode::Prompt.mark()];
        body.extend_from_slice(&self.session);
        body.extend_from_slice(&self.identity);
        body.extend_from_slice(&self.ephemeral);
        body
    }

    /// O conteúdo e a assinatura, que falta conferir.
    fn read(message: &[u8], mark: u8) -> Result<(Self, &[u8], &[u8]), Refused> {
        if message.len() != HELLO_SIZE || message[..3] != [mark, VERSION, Mode::Prompt.mark()] {
            return Err(Refused::Malformed);
        }
        let (body, signature) = message.split_at(BODY);
        let part = |from: usize| body[from..from + 32].try_into().map_err(|_| Refused::Malformed);
        let session = body[3..19].try_into().map_err(|_| Refused::Malformed)?;
        Ok((Self { session, identity: part(19)?, ephemeral: part(51)? }, body, signature))
    }
}
