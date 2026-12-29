//! O lado de quem leva o arrasto: cancela o de cá, manda os ficheiros e, quando o rato atravessa
//! com o botão ainda premido, diz ao nó que o continue. Largar é o largar de sempre, que segue
//! para o nó como qualquer botão.
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::Instant;

use crate::dropzone;
use crate::hub::Hub;
use crate::input::{Input, keys};
use crate::wire::frames::CARRY;

/// Entre cancelar aqui e atravessar; depois já não é o mesmo gesto.
const CROSSING: Duration = Duration::from_secs(5);

pub(super) struct Out {
    node: String,
    batch: u32,
    crossed: bool,
    /// Já se desistiu, mas o rato anda noutro nó com o botão premido: falta apanhar o largar.
    gone: bool,
    since: Instant,
}

/// O que um gesto daqui diz sobre o arrasto que vai a atravessar.
#[derive(Clone, Copy, PartialEq)]
pub enum Gesture {
    Other,
    Released,
    Cancelled,
}

pub fn gesture_of(input: &Input) -> Gesture {
    match *input {
        // O principal é o esquerdo ou, com os botões trocados, o direito.
        Input::Button(button, false) if button == keys::LEFT_BUTTON || button == keys::LEFT_BUTTON + 1 => Gesture::Released,
        Input::Key(keys::ESCAPE, true) => Gesture::Cancelled,
        _ => Gesture::Other,
    }
}

impl Hub {
    /// O arrasto chegou à borda: acaba aqui e segue para o nó.
    pub(in crate::hub) fn carry_out(&mut self, node: String, paths: Vec<PathBuf>) {
        let batch = getrandom::u32().unwrap_or_default();
        if self.carry.out.is_some() || !self.carry_files(&node, paths, batch) {
            return;
        }
        dropzone::carrying(true);
        dropzone::cancel_drag();
        eprintln!("atravessar o arrasto: cancelado aqui; continua quando o rato passar para o nó");
        self.carry.out = Some(Out { node, batch, crossed: false, gone: false, since: Instant::now() });
    }

    /// O botão continua premido e o rato empurra a borda: se já está no nó, ele que continue.
    pub(super) fn carried_over(&mut self) {
        let target = self.pilot.target();
        let Some(out) = self.carry.out.as_mut().filter(|out| !out.crossed && !out.gone && target.as_ref() == Some(&out.node)) else { return };
        out.crossed = true;
        if let Some(peer) = self.peers.get_mut(&out.node) {
            peer.drive(CARRY, frame(true, out.batch));
        }
    }

    pub(in crate::hub) fn carry_follows(&mut self, gesture: Gesture) {
        self.offer_follows(gesture);
        self.ghost_follows(gesture);
        let Some(out) = &self.carry.out else { return };
        let target = self.pilot.target();
        let there = out.crossed && target.as_ref() == Some(&out.node);
        // Largado com o rato fora daqui: o sistema daqui não o viu.
        if gesture == Gesture::Released && target.is_some() {
            dropzone::released();
            return self.end_carry(!there);
        }
        if gesture == Gesture::Cancelled || out.crossed && !there {
            self.give_up_carry();
        }
    }

    /// Desiste; em casa o largar já é visto pelo sistema, fora ainda há que o apanhar.
    fn give_up_carry(&mut self) {
        if self.pilot.target().is_none() {
            return self.end_carry(true);
        }
        let Some(out) = self.carry.out.as_mut().filter(|out| !out.gone) else { return };
        out.gone = true;
        if let Some(peer) = self.peers.get_mut(&out.node) {
            peer.drive(CARRY, frame(false, out.batch));
        }
    }

    /// `cancel`: o nó deita fora o que ia continuar, sem largar nada.
    pub(in crate::hub) fn end_carry(&mut self, cancel: bool) {
        let Some(out) = self.carry.out.take() else { return };
        dropzone::carrying(false);
        if cancel
            && !out.gone
            && let Some(peer) = self.peers.get_mut(&out.node)
        {
            peer.drive(CARRY, frame(false, out.batch));
        }
    }

    /// Ficou sem este nó.
    pub(in crate::hub) fn drop_carry_of(&mut self, node: &str) {
        self.drop_offer_of(node);
        if self.carry.out.as_ref().is_some_and(|out| out.node == node) {
            self.end_carry(false);
        }
    }

    /// O interruptor desligado a meio: não continua lá.
    pub(super) fn recheck_carry_out(&mut self) {
        let off = |out: &&Out| self.peers.get(&out.node).is_none_or(|peer| !peer.node.clipboard_files);
        if self.carry.out.as_ref().filter(|out| !out.gone).filter(off).is_some() {
            self.give_up_carry();
        }
    }

    pub(super) fn carry_out_tick(&mut self) {
        // Desistido e já de volta: o largar daqui vê-o o próprio sistema.
        if self.carry.out.as_ref().is_some_and(|out| out.gone) && self.pilot.target().is_none() {
            self.end_carry(false);
        }
        if self.carry.out.as_ref().is_some_and(|out| !out.crossed && !out.gone && out.since.elapsed() > CROSSING) {
            eprintln!("atravessar o arrasto: o rato não passou com o botão premido; desiste-se, sem copiar nada");
            self.give_up_carry();
        }
    }
}

fn frame(on: bool, batch: u32) -> Vec<u8> {
    [&[u8::from(on)][..], &batch.to_be_bytes()].concat()
}
