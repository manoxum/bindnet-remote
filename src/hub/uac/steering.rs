//! No controlador: o que passa pela borda vira gestos assinados.
use std::time::Duration;

use bindnet_uac::{Gesture, Key, Mode, Signer};
use tokio::time::Instant;

use crate::hub::Peer;
use crate::input::keys::scan;
use crate::wire::frames::{self, BUTTON, KEY, MOTION, SCROLL, UAC_GESTURE};

/// Num UAC o ajudante confere tudo a cada gesto (7 ms, 11 nos piores, medidos num Windows): um rato rápido
/// enchia a fila e o cursor atrasava-se. Os movimentos juntam-se até passar este tempo.
const GAP: Duration = Duration::from_millis(12);

/// Os gestos assinados para um nó, com o que falta andar.
pub struct Steering {
    pub(super) signer: Signer,
    rest: (f32, f32),
    /// Quando pode seguir o próximo movimento.
    next: Option<Instant>,
    /// Está lá agora. Ao voltar a entrar, o mesmo desafio continua a contagem.
    pub(super) open: bool,
}

impl Steering {
    pub(super) fn new(signer: Signer) -> Self {
        Self { signer, rest: (0.0, 0.0), next: None, open: true }
    }

    /// O gesto que corresponde a esta mensagem; a um UAC as letras e as outras teclas não vão.
    fn gesture(&mut self, kind: u8, data: &[u8]) -> Option<Gesture> {
        let small = |value: i32| value.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        match kind {
            MOTION => {
                let (x, y) = frames::read_motion(data)?;
                self.rest = (self.rest.0 + x, self.rest.1 + y);
                self.next.is_none_or(|next| next <= Instant::now()).then(|| self.moved())?
            }
            SCROLL => frames::read_scroll(data).map(|(x, y)| Gesture::Wheel(small(x), small(y))),
            BUTTON => frames::read_code(data).and_then(|(code, down)| match code {
                272..=274 => Some(Gesture::Button((code - 272) as u8, down)),
                _ => None,
            }),
            KEY => frames::read_code(data).and_then(|(code, down)| match (self.signer.mode(), code) {
                (Mode::Window | Mode::Lock, _) => scan(code).map(|(code, extended)| Gesture::Scan(code, extended, down)),
                (Mode::Prompt, 28 | 96) => Some(Gesture::Key(Key::Enter, down)),
                (Mode::Prompt, 1) => Some(Gesture::Key(Key::Escape, down)),
                (Mode::Prompt, 15) => Some(Gesture::Key(Key::Tab, down)),
                _ => None,
            }),
            _ => None,
        }
    }

    /// O que falta andar, em píxeis inteiros.
    fn moved(&mut self) -> Option<Gesture> {
        let (x, y) = (self.rest.0 as i16, self.rest.1 as i16);
        if (x, y) == (0, 0) {
            return None;
        }
        self.rest = (self.rest.0 - f32::from(x), self.rest.1 - f32::from(y));
        self.next = (self.signer.mode() == Mode::Prompt).then(|| Instant::now() + GAP);
        Some(Gesture::Move(x, y))
    }

    /// Quando mandar o que ficou à espera; sem isto o último pedaço só seguia com o gesto seguinte.
    fn due(&self) -> Option<Instant> {
        self.next.filter(|_| self.open && (self.rest.0.abs() >= 1.0 || self.rest.1.abs() >= 1.0))
    }
}

impl Peer {
    pub(in crate::hub) fn moves_due(&self) -> Option<Instant> {
        self.uac.as_ref().and_then(|steering| steering.due())
    }

    /// O movimento que esperava a sua vez.
    pub(in crate::hub) fn send_moves(&mut self) {
        let Some(steering) = self.uac.as_mut().filter(|steering| steering.due().is_some()) else { return };
        if let Some(gesture) = steering.moved() {
            let message = steering.signer.sign(gesture);
            self.links.send(UAC_GESTURE, message);
        }
    }

    /// Um gesto que passou pela borda: com um UAC, o bloqueio ou uma janela de administrador lá, vai
    /// assinado ou não vai.
    pub fn steer(&mut self, kind: u8, data: Vec<u8>) {
        if kind != MOTION {
            self.send_moves(); // um clique é onde o cursor já devia estar
        }
        let Some(steering) = self.uac.as_mut().filter(|steering| steering.open) else { return self.drive(kind, data) };
        if let Some(gesture) = steering.gesture(kind, &data) {
            let message = steering.signer.sign(gesture);
            self.links.send(UAC_GESTURE, message);
        }
    }

    /// Entra-se de novo: se ainda houver um UAC ou uma janela aberta, o nó volta a dizê-lo.
    pub(in crate::hub) fn pause_signing(&mut self) {
        if let Some(steering) = self.uac.as_mut() {
            (steering.open, steering.rest, steering.next) = (false, (0.0, 0.0), None);
        }
    }

    /// Várias vezes por segundo: sem isto, o ajudante larga o que está premido.
    pub(in crate::hub) fn confirm_signed(&mut self) {
        if let Some(message) = self.uac.as_mut().filter(|steering| steering.open).and_then(|steering| steering.signer.hold()) {
            self.links.send(UAC_GESTURE, message);
        }
    }
}

#[cfg(test)]
mod tests;
