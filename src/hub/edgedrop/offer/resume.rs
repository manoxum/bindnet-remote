//! Ir e voltar sem largar: o arrasto começado no computador controlado veio para casa como
//! referência; se o rato lá voltar com o botão premido, o arrasto recomeça lá com os mesmos
//! ficheiros. Nada se envia nem copia.
use tokio::time::Instant;

use super::window::Load;
use crate::hub::Hub;
use crate::hub::edgedrop::note::note;
use crate::input::keys;
use crate::wire::frames::CARRY;

impl Hub {
    /// Do lado que controla: o rato voltou ao nó de onde a referência veio. `false`: não se retoma.
    pub(in crate::hub::edgedrop) fn resume_there(&mut self) -> bool {
        let target = self.pilot.target();
        let Some(ghost) = self.carry.land.ghost.as_ref().filter(|ghost| target.as_ref() == Some(&ghost.node)) else { return false };
        let (node, batch, window) = (ghost.node.clone(), ghost.batch, ghost.window);
        let can = |greeting: &crate::wire::messages::Greeting| if window { greeting.can.window_resumes } else { greeting.can.drag_resumes };
        let able = self.peers.get(&node).is_some_and(|peer| peer.greeting.as_ref().is_some_and(can));
        if !able {
            return false;
        }
        self.hide_ghost(false);
        self.pilot.adopt_button();
        if let Some(peer) = self.peers.get_mut(&node) {
            peer.drive(CARRY, [&[1][..], &batch.to_be_bytes()].concat());
            note("o rato voltou com o botão premido: o arrasto recomeça lá");
        }
        true
    }

    /// Do lado controlado: o lote é um que daqui se ofereceu a quem agora volta com ele.
    pub(in crate::hub::edgedrop) fn resume_here(&mut self, node: &str, batch: u32) -> bool {
        let mine = |offer: &mut super::Offer| offer.node == node && offer.batch == batch && offer.shown && !offer.carried;
        if self.carry.offer.as_mut().is_some_and(|offer| mine(offer) && matches!(offer.load, Load::Window(..))) {
            // A janela não recomeça um arrasto do sistema: o esqueleto segue o ponteiro dele aqui.
            self.ghost_at_home();
            if let Some(peer) = self.peers.get_mut(node) {
                peer.held.set(keys::LEFT_BUTTON, true);
            }
            return true;
        }
        let Some(offer) = self.carry.offer.take_if(mine) else { return false };
        let Load::Files(paths) = offer.load else { return true };
        if let Some(peer) = self.peers.get_mut(node) {
            // O botão é o dele, ainda premido: conta para saber de quem é o arrasto e se volta à borda.
            peer.held.set(keys::LEFT_BUTTON, true);
        }
        let into = self.landing(node, batch);
        (into.files, into.wanted) = (Some((None, paths)), Some(Instant::now()));
        self.start_landing();
        true
    }
}
