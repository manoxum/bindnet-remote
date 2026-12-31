//! O lado de quem controla: assina os gestos para a sessão que o outro computador mostrou. Uma
//! chave por computador controlado, para um gesto feito para um não servir noutro.
use ring::rand::{SecureRandom, SystemRandom};

use crate::identity::Identity;
use crate::{CHALLENGE_SIZE, GESTURE, Gesture, Mode, Refused};

pub struct Signer {
    identity: Identity,
    mode: Mode,
    /// O que se mandou premir e ainda não largar.
    held: Vec<Gesture>,
    session: [u8; 16],
    /// Ao acaso: se o agente mostrar duas vezes o mesmo desafio, os dois fluxos não se misturam.
    stream: [u8; 8],
    sent: u64,
}

impl Signer {
    pub fn answer(identity: Identity, challenge: &[u8]) -> Result<Self, Refused> {
        let mode = Mode::of(challenge).filter(|_| challenge.len() == CHALLENGE_SIZE).ok_or(Refused::Malformed)?;
        let session = challenge[1..].try_into().map_err(|_| Refused::Malformed)?;
        let mut stream = [0; 8];
        SystemRandom::new().fill(&mut stream).map_err(|_| Refused::Closed)?;
        Ok(Self { identity, mode, held: Vec::new(), session, stream, sent: 0 })
    }

    /// Já responde a este desafio: recomeçar a contagem fazia recusar tudo.
    pub fn answers(&self, challenge: &[u8]) -> bool {
        Mode::of(challenge) == Some(self.mode) && challenge[1..] == self.session
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// A confirmação do que está premido, se houver; repete-se bem antes de `SILENCE`.
    pub fn hold(&mut self) -> Option<Vec<u8>> {
        (self.mode == Mode::Window && !self.held.is_empty()).then(|| self.sign(Gesture::Hold))
    }

    pub fn sign(&mut self, gesture: Gesture) -> Vec<u8> {
        if let Some(pressed) = gesture.pressed() {
            self.held.retain(|one| *one != pressed);
            if gesture == pressed {
                self.held.push(pressed);
            }
        }
        self.sent += 1;
        let mut message = vec![GESTURE];
        message.extend_from_slice(&self.session);
        message.extend_from_slice(&self.stream);
        message.extend_from_slice(&self.sent.to_be_bytes());
        message.extend_from_slice(&gesture.encode());
        let signature = self.identity.sign(self.mode.domain(), &[&message]);
        message.extend_from_slice(&signature);
        message
    }
}
