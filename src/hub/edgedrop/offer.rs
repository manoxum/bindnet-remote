//! O lado que arrasta, por referência: o arrasto de cá já foi cancelado e nada se envia até o
//! outro lado dizer onde se largou.
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::Instant;

use super::frame::{BACK, CANCEL, label, message};
use super::note::note;
use super::out::Gesture;
use crate::dropzone;
use crate::hub::Hub;
use crate::preview::Source;
use crate::wire::frames::CARRY;

/// Entre cancelar e atravessar; depois já não é o mesmo gesto.
const CROSSING: Duration = Duration::from_secs(5);
/// Com a referência do outro lado, à espera de ser largada.
const LONGEST: Duration = Duration::from_secs(90);

mod resume;
mod state;
mod window;
pub(in crate::hub::edgedrop) use state::Offer;
use window::Load;

impl Hub {
    pub(in crate::hub) fn caught(&mut self, node: String, paths: Vec<PathBuf>) {
        // Apanhado o arrasto que aqui se injetou: o botão dele solta-se já.
        self.end_landing_caught();
        let Some(peer) = self.peers.get_mut(&node).filter(|peer| peer.takes_ghost() && peer.node.clipboard_files) else {
            return note("arrasto apanhado, mas o nó já não o aceita (ligação ou interruptor)");
        };
        let batch = getrandom::u32().unwrap_or_default();
        // Arrastado com o rato dele: não sai daqui com o botão premido, volta ele para casa.
        let theirs = peer.is_steering_me();
        let label = label(&paths);
        note(if theirs { "arrasto apanhado: o rato do outro volta para casa com a referência" } else { "arrasto apanhado: à espera que o rato passe" });
        if theirs {
            peer.links.send(CARRY, message(BACK, batch, &label));
        }
        dropzone::carrying(!theirs);
        self.make_preview(&node, batch, paths.first().map(|path| Source::File(path.clone())));
        let load = Load::Files(paths);
        self.carry.offer = Some(Offer { node, batch, load, label, shown: theirs, carried: !theirs, released: false, since: Instant::now(), preview: None });
    }

    /// O botão continua premido e o rato já está no nó: mostra-se lá a referência.
    pub(super) fn offer_crossed(&mut self) {
        let target = self.pilot.target();
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| !offer.shown && target.as_ref() == Some(&offer.node)) else { return };
        offer.shown = true;
        note("o rato passou com o botão premido: referência pedida ao outro lado");
        if let Some(peer) = self.peers.get_mut(&offer.node) {
            peer.drive(CARRY, offer.crossing());
        }
        self.send_preview();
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
                note("largado no outro lado: à espera do pedido dos ficheiros");
            }
            Gesture::Released => {
                // Largado com o rato fora daqui: o sistema daqui não o viu e julgava-o premido.
                if target.is_some() {
                    dropzone::released();
                }
                self.give_up_offer("largado antes de a referência estar no outro lado");
            }
            Gesture::Cancelled => self.give_up_offer("cancelado com Escape"),
            // O rato voltou atrás.
            Gesture::Other if offer.shown && !there => self.give_up_offer("o rato saiu do computador de destino"),
            Gesture::Other => {}
        }
    }

    /// O outro lado disse onde se largou: agora sim, envia-se.
    pub(super) fn offer_wanted(&mut self, node: &str, batch: u32) {
        // O que daqui se levou só sai depois de o botão ter sido largado aqui.
        let ready = |offer: &mut Offer| offer.node == node && offer.batch == batch && offer.shown && (!offer.carried || offer.released);
        let Some(offer) = self.carry.offer.take_if(ready) else {
            return note("pedido de envio sem oferta à espera (expirou, ou o botão daqui não foi visto a subir)");
        };
        dropzone::carrying(false);
        match offer.load {
            Load::Window(window, _) => self.lift_wanted(node.into(), window),
            Load::Files(paths) => {
                if !self.carry_files(node, paths, batch) {
                    note("pedido de envio recebido, mas o nó já não o aceita");
                }
            }
        }
    }

    fn give_up_offer(&mut self, why: &str) {
        note(why);
        self.drop_offer(true);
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
            note("o outro lado desistiu (recusou, não mostrou a referência, ou largou-se cedo demais)");
            self.drop_offer(false);
        }
    }

    pub(super) fn offer_gone(&mut self, node: &str) {
        if self.carry.offer.as_ref().is_some_and(|offer| offer.node == node) {
            note("perdeu-se a ligação ao nó da oferta");
            self.drop_offer(false);
        }
    }

    pub(super) fn recheck_offer(&mut self) {
        let off = |offer: &&Offer| !self.covers(offer);
        if self.carry.offer.as_ref().filter(off).is_some() {
            self.give_up_offer("o acordo ou a ligação deixaram de o cobrir");
        }
    }

    pub(super) fn offer_tick(&mut self) {
        let late = |offer: &&Offer| offer.since.elapsed() > if offer.shown { LONGEST } else { CROSSING };
        if let Some(offer) = self.carry.offer.as_ref().filter(late) {
            let why =
                if offer.shown { "não se largaram a tempo; nada foi enviado" } else { "o rato não passou para o outro computador em 5 s; nada foi enviado" };
            self.give_up_offer(why);
        }
    }
}
