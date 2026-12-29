//! O lado que arrasta, por referência: o arrasto de cá já foi cancelado e nada se envia até o
//! outro lado dizer onde se largou.
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::Instant;

use super::out::Gesture;
use crate::dropzone;
use crate::hub::Hub;
use crate::wire::frames::CARRY;

/// Entre cancelar e atravessar; depois já não é o mesmo gesto.
const CROSSING: Duration = Duration::from_secs(5);
/// Com a referência do outro lado, à espera de ser largada.
const LONGEST: Duration = Duration::from_secs(90);

/// Os tipos de `CARRY` da travessia por referência (0 e 1 são os do arrasto a continuar).
pub const CANCEL: u8 = 0;
pub const GHOST: u8 = 2;
pub const SEND: u8 = 3;
pub const BACK: u8 = 4;

pub(super) struct Offer {
    node: String,
    batch: u32,
    paths: Vec<PathBuf>,
    /// O que se lê na referência; lê-se o disco uma só vez, ao apanhar.
    label: String,
    /// A referência já está do outro lado; e se foi este rato que a levou.
    shown: bool,
    carried: bool,
    /// Largada: espera-se o pedido do envio.
    released: bool,
    since: Instant,
}

pub fn message(kind: u8, batch: u32, label: &str) -> Vec<u8> {
    [&[kind][..], &batch.to_be_bytes(), label.as_bytes()].concat()
}

/// O que se lê na referência: o primeiro nome (com `/` se for pasta) e quantos mais.
fn label(paths: &[PathBuf]) -> String {
    let first = paths.first().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut first: String = first.chars().filter(|c| !c.is_control()).take(60).collect();
    if paths.first().is_some_and(|path| path.is_dir()) {
        first.push('/');
    }
    match paths.len() {
        0 | 1 => first,
        more => format!("{first} (+{})", more - 1),
    }
}

impl Hub {
    pub(in crate::hub) fn caught(&mut self, node: String, paths: Vec<PathBuf>) {
        let Some(peer) = self.peers.get_mut(&node).filter(|peer| peer.takes_ghost() && peer.node.clipboard_files) else { return };
        let batch = getrandom::u32().unwrap_or_default();
        // Arrastado com o rato dele: não sai daqui com o botão premido, volta ele para casa.
        let theirs = peer.is_steering_me();
        let label = label(&paths);
        if theirs {
            peer.links.send(CARRY, message(BACK, batch, &label));
        }
        dropzone::carrying(!theirs);
        self.carry.offer = Some(Offer { node, batch, paths, label, shown: theirs, carried: !theirs, released: false, since: Instant::now() });
    }

    /// O botão continua premido e o rato já está no nó: mostra-se lá a referência.
    pub(super) fn offer_crossed(&mut self) {
        let target = self.pilot.target();
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| !offer.shown && target.as_ref() == Some(&offer.node)) else { return };
        offer.shown = true;
        if let Some(peer) = self.peers.get_mut(&offer.node) {
            peer.drive(CARRY, message(GHOST, offer.batch, &offer.label));
        }
    }

    pub(super) fn offer_follows(&mut self, gesture: Gesture) {
        // Corre em cada movimento do rato: sem oferta, nada se copia.
        if self.carry.offer.is_none() {
            return;
        }
        let target = self.pilot.target();
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.carried && !offer.released) else { return };
        let there = offer.shown && target.as_ref() == Some(&offer.node);
        match gesture {
            Gesture::Released if there => {
                offer.released = true;
                dropzone::carrying(false);
                dropzone::released();
            }
            Gesture::Released => self.drop_offer(true),
            Gesture::Cancelled => self.drop_offer(true),
            // O rato voltou atrás.
            Gesture::Other if offer.shown && !there => self.drop_offer(true),
            Gesture::Other => {}
        }
    }

    /// O outro lado disse onde se largou: agora sim, envia-se.
    pub(super) fn offer_wanted(&mut self, node: &str, batch: u32) {
        // O que daqui se levou só sai depois de o botão ter sido largado aqui.
        let ready = |offer: &mut Offer| offer.node == node && offer.batch == batch && offer.shown && (!offer.carried || offer.released);
        let Some(offer) = self.carry.offer.take_if(ready) else { return };
        dropzone::carrying(false);
        self.carry_files(node, offer.paths, batch);
    }

    /// `tell`: o outro lado tira a referência.
    pub(in crate::hub) fn drop_offer(&mut self, tell: bool) {
        let Some(offer) = self.carry.offer.take() else { return };
        dropzone::carrying(false);
        if let Some(peer) = self.peers.get_mut(&offer.node).filter(|_| tell && offer.shown) {
            peer.links.send(CARRY, message(CANCEL, offer.batch, ""));
        }
    }

    pub(super) fn offer_cancelled(&mut self, node: &str, batch: u32) {
        if self.carry.offer.as_ref().is_some_and(|offer| offer.node == node && offer.batch == batch) {
            self.drop_offer(false);
        }
    }

    pub(super) fn offer_gone(&mut self, node: &str) {
        if self.carry.offer.as_ref().is_some_and(|offer| offer.node == node) {
            self.drop_offer(false);
        }
    }

    pub(super) fn recheck_offer(&mut self) {
        let off = |offer: &&Offer| self.peers.get(&offer.node).is_none_or(|peer| !peer.node.clipboard_files);
        if self.carry.offer.as_ref().filter(off).is_some() {
            self.drop_offer(true);
        }
    }

    pub(super) fn offer_tick(&mut self) {
        let late = |offer: &&Offer| offer.since.elapsed() > if offer.shown { LONGEST } else { CROSSING };
        if self.carry.offer.as_ref().filter(late).is_some() {
            eprintln!("atravessar ficheiros: não se largaram a tempo; nada foi enviado");
            self.drop_offer(true);
        }
    }
}
