//! O lado que recebe a referência: segue o ponteiro, e ao largar pede o envio para a pasta apontada.
use std::time::Duration;

use tokio::time::Instant;

use super::frame::{BACK, CANCEL, GHOST, SEND, message};
use super::note::note;
use crate::dropzone::{self, Spot};
use crate::hub::{Event, Hub};
use crate::wire::frames::CARRY;

/// Um largar mais cedo que isto não é da referência: a pessoa ainda nem a viu.
const SEEN: Duration = Duration::from_millis(300);
/// Depois de pedir o envio, quanto se espera pela lista.
const LIST: Duration = Duration::from_secs(30);
/// Uma referência que ninguém larga.
const SHOWN_FOR: Duration = Duration::from_secs(90);

pub(super) struct Ghost {
    pub(super) node: String,
    batch: u32,
    /// O botão é o daqui (o arrasto veio do computador que este controla).
    pub(super) local: bool,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Land {
    pub(super) ghost: Option<Ghost>,
    /// Pedido já feito: o lote e a pasta.
    waiting: Option<(String, u32, Spot, Instant)>,
}

impl super::Carry {
    /// O lote que se pediu ao largar, e para que pasta vai.
    pub(in crate::hub) fn expects(&mut self, node: &str, batch: u32) -> Option<Spot> {
        self.land.waiting.take_if(|waiting| waiting.0 == node && waiting.1 == batch).map(|waiting| waiting.2)
    }
}

impl Hub {
    pub(in crate::hub) fn carry_frame(&mut self, node: &str, data: &[u8]) {
        let Some((&kind, rest)) = data.split_first() else { return };
        let Some((batch, label)) = rest.split_at_checked(4) else { return };
        let batch = u32::from_be_bytes(batch.try_into().unwrap_or_default());
        let label: String = String::from_utf8_lossy(label).chars().filter(|c| !c.is_control()).take(80).collect();
        match kind {
            // Só quem manda neste computador mostra cá uma referência; um nó «só ver» não.
            GHOST if self.peers.get(node).is_some_and(|peer| peer.node.drives_me()) => self.show_ghost(node, batch, label, false),
            // Arrastámos no nó com o rato daqui, ainda premido: o rato volta, e a referência com ele.
            BACK if self.pilot.target().as_deref() == Some(node) && self.pilot.drags_home() && self.land_refusal(node, true).is_none() => {
                let before = self.pilot.target();
                self.pilot.abort(&mut self.peers);
                self.crossed(before, None);
                self.show_ghost(node, batch, label, true);
            }
            GHOST | BACK => {
                note(match () {
                    _ if kind == GHOST => "referência recusada: esse nó não manda neste computador (acordo ou «só ver»)",
                    _ if self.pilot.target().as_deref() != Some(node) => "volta recusada: o rato daqui já não está nesse nó",
                    _ if !self.pilot.drags_home() => "volta recusada: sem empurrão para este computador com o botão premido há menos de 3 s",
                    _ => self.land_refusal(node, true).unwrap_or("volta recusada"),
                });
                if let Some(peer) = self.peers.get_mut(node) {
                    peer.links.send(CARRY, message(CANCEL, batch, ""));
                }
            }
            SEND => self.offer_wanted(node, batch),
            CANCEL => {
                self.offer_cancelled(node, batch);
                if self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.node == node && ghost.batch == batch) {
                    self.hide_ghost(false);
                }
                self.carry_in(node, data);
            }
            _ => self.carry_in(node, data),
        }
    }

    fn show_ghost(&mut self, node: &str, batch: u32, label: String, local: bool) {
        if let Some(why) = self.land_refusal(node, local) {
            return note(why);
        }
        self.hide_ghost(true);
        // De quem é o que vai cair aqui.
        let label = self.peers.get(node).map_or_else(|| label.clone(), |peer| format!("{label} · {}", peer.node.name));
        self.carry.land.ghost = Some(Ghost { node: node.into(), batch, local, since: Instant::now() });
        let (spot, events, node) = (dropzone::ghost(label, local), self.events.clone(), node.to_string());
        tokio::spawn(async move {
            let _ = events.send(Event::Landed { node, batch, spot: spot.await });
        });
    }

    pub(in crate::hub) fn ghost_landed(&mut self, node: &str, batch: u32, spot: Option<Spot>) {
        let Some(ghost) = self.carry.land.ghost.take_if(|ghost| ghost.node == node && ghost.batch == batch) else { return };
        let refusal = self.land_refusal(node, ghost.local);
        let allowed = refusal.is_none() && (ghost.local || self.peers.get(node).is_some_and(|peer| peer.node.drives_me()));
        let Some(peer) = self.peers.get_mut(node) else { return };
        let kind = match spot {
            Some(spot) if allowed && ghost.since.elapsed() >= SEEN => {
                peer.clip.inbound.expect(batch, !ghost.local);
                self.carry.land.waiting = Some((node.into(), batch, spot.taken_by(ghost.local), Instant::now()));
                note("referência largada: pedem-se os ficheiros");
                SEND
            }
            spot => {
                note(match spot {
                    None => "desistiu-se da referência (Escape, saída, ou o sistema não a conseguiu mostrar)",
                    Some(_) if !allowed => refusal.unwrap_or("o nó deixou de mandar aqui"),
                    Some(_) => "largada antes de a referência se ver (menos de 300 ms)",
                });
                CANCEL
            }
        };
        peer.links.send(CARRY, message(kind, batch, ""));
    }

    /// A lista pedida que não veio, e a referência esquecida, acabam.
    pub(super) fn land_tick(&mut self) {
        let coming = |node: &str, batch| self.peers.get(node).is_some_and(|peer| peer.clip.inbound.holds(batch));
        if self.carry.land.waiting.take_if(|(node, batch, _, since)| since.elapsed() > LIST && !coming(node, *batch)).is_some() {
            note("os ficheiros pedidos não chegaram a começar em 30 s");
        }
        if self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.since.elapsed() > SHOWN_FOR) {
            note("referência à vista há 90 s sem se largar: retirada");
            self.hide_ghost(true);
        }
    }

    /// Ficou sem este nó: a referência dele e a oferta a ele acabam.
    pub(super) fn drop_offer_of(&mut self, node: &str) {
        if self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.node == node) {
            self.hide_ghost(false);
        }
        self.carry.land.waiting.take_if(|waiting| waiting.0 == node);
        self.offer_gone(node);
    }

    /// `tell`: quem ofereceu fica a saber que já não se quer.
    pub(in crate::hub) fn hide_ghost(&mut self, tell: bool) {
        let Some(ghost) = self.carry.land.ghost.take() else { return };
        dropzone::unghost();
        if let Some(peer) = self.peers.get_mut(&ghost.node).filter(|_| tell) {
            peer.links.send(CARRY, message(CANCEL, ghost.batch, ""));
        }
    }
}
