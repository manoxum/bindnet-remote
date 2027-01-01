//! Do lado que recebe: o esqueleto de uma janela, o rato daqui que volta a casa e o tirar da referência.
use std::future::Future;

use tokio::time::Instant;

use super::Ghost;
use crate::dropzone::{self, Spot};
use crate::hub::edgedrop::frame::{CANCEL, message, read_window};
use crate::hub::edgedrop::note::note;
use crate::hub::{Event, Hub};
use crate::wire::frames::CARRY;

impl Hub {
    /// Um `CARRY` de janela; estragado, não se faz nada.
    pub(super) fn skeleton_asked(&mut self, node: &str, batch: u32, data: &[u8], back: bool) {
        if let Some((size, title)) = read_window(data) {
            self.window_skeleton(node, batch, size, &title, back);
        }
    }

    /// O rato daqui, com o botão premido, volta do nó.
    pub(super) fn come_home(&mut self) {
        let before = self.pilot.target();
        self.pilot.abort(&mut self.peers);
        self.crossed(before, None);
    }

    /// O esqueleto de uma janela de `node`: já se viu que o acordo deixa mostrá-la aqui.
    pub(in crate::hub) fn show_skeleton(&mut self, node: &str, batch: u32, size: (u16, u16), label: String, local: bool) {
        self.hide_ghost(true);
        if local {
            self.come_home();
        }
        note("esqueleto à vista cá");
        self.carry.land.ghost = Some(Ghost { node: node.into(), batch, local, since: Instant::now(), window: true });
        self.await_spot(node, batch, dropzone::ghost(label, local, Some(size)));
        self.show_preview();
    }

    pub(in crate::hub::edgedrop) fn await_spot(&mut self, node: &str, batch: u32, spot: impl Future<Output = Option<Spot>> + Send + 'static) {
        let (events, node) = (self.events.clone(), node.to_string());
        tokio::spawn(async move {
            let _ = events.send(Event::Landed { node, batch, spot: spot.await });
        });
    }

    /// `tell`: quem ofereceu fica a saber que já não se quer.
    pub(in crate::hub) fn hide_ghost(&mut self, tell: bool) {
        let Some(ghost) = self.carry.land.ghost.take() else { return };
        crate::appwindow::doors::ways(vec![]);
        dropzone::unghost();
        if let Some(peer) = self.peers.get_mut(&ghost.node).filter(|_| tell) {
            note("referência retirada deste lado: quem a ofereceu é avisado");
            peer.links.send(CARRY, message(CANCEL, ghost.batch, ""));
        }
    }
}
