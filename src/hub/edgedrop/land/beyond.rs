//! Levar um arrasto de dentro da janela que mostra outro computador para outro ecrã. O arrasto é desse
//! computador: ele apanha-o na porta e diz o que é (`BACK`). A partir daí a referência segue o ponteiro
//! daqui, como a de um arrasto que voltou a casa, e vale o sítio onde o rato está mesmo. Os ficheiros
//! só saem de lá depois de se largar.
use tokio::time::Instant;

use crate::dropzone::{self, Spot};
use crate::hub::Hub;
use crate::hub::edgedrop::note::{fresh, note};
use crate::hub::edgedrop::offer::{Load, Offer};
use crate::wire::frames::{LEAVE, Side};

impl Hub {
    /// Um arrasto deste rato, dentro da janela que mostra um nó, está numa porta: o nó, o lado e o computador do
    /// outro lado (`None`: este). `dropped`: conta também se acabou de se largar nela.
    fn pulled_to(&self, side: Option<Side>, dropped: bool) -> Option<(String, Side, Option<String>)> {
        let (node, pull) = self.carry.shown.pull.as_ref()?;
        let size = self.peers.get(node).filter(|peer| peer.window.is_some() && peer.node.is_mine_to_control())?.shown_size();
        let there = |at: Side| pull.at_door(at, size) || dropped && pull.just_dropped(at, size);
        let (side, _, to) = self.around_shown(node).into_iter().find(|(at, ..)| side.is_none_or(|side| side == *at) && there(*at))?;
        self.land_refusal(node, true).is_none().then(|| (node.clone(), side, to))
    }

    /// O rato empurrou esta borda. `true`: leva um arrasto de dentro da janela, que o nó ainda não disse ter apanhado.
    /// Espera-se na porta: pode não ser de ficheiros, e então o rato não sai dali com o botão premido.
    pub(in crate::hub) fn pull_crosses(&mut self, side: Side) -> bool {
        if !self.pull_waits(side) {
            return false;
        }
        let before = self.pilot.target();
        self.pilot.abort(&mut self.peers);
        if before.is_some() {
            self.crossed(before, None);
        }
        true
    }

    /// O rato já anda noutro lado: o que se premiu na janela deixou de contar.
    pub(in crate::hub) fn pull_gone(&mut self) {
        if let Some((_, pull)) = &mut self.carry.shown.pull {
            pull.forget();
        }
    }

    pub(in crate::hub::edgedrop) fn pull_waits(&self, side: Side) -> bool {
        self.carry.offer.is_none() && self.pulled_to(Some(side), false).is_some()
    }

    /// O nó apanhou o arrasto. Só se acredita se este rato o levou mesmo até à porta.
    pub(super) fn pulled_back(&mut self, node: &str, batch: u32, label: &str) -> bool {
        if self.carry.offer.is_some() || self.carry.out.is_some() {
            return false;
        }
        let Some((from, side, to)) = self.pulled_to(None, true).filter(|found| found.0 == node) else { return false };
        let size = self.peers.get(node).map_or((0, 0), |peer| peer.shown_size());
        let dropped = self.carry.shown.pull.as_ref().is_some_and(|(_, pull)| pull.just_dropped(side, size));
        self.pull_gone();
        fresh();
        if dropped {
            note("largado na porta mal o nó o apanhou");
            self.fetch(&from, batch, Spot::Folder(None), to.map(|to| (to, None)));
            return true;
        }
        note("apanhado dentro da projeção: a referência segue o rato daqui");
        // O botão já não é para o nó: lá solta-se, com o arrasto já cancelado.
        if let Some(peer) = self.peers.get_mut(node) {
            peer.drive(LEAVE, vec![]);
        }
        dropzone::carrying(true);
        let load = Load::Beyond { from: from.clone(), batch };
        self.carry.offer = Some(Offer {
            node: from,
            batch,
            load,
            label: label.to_string(),
            shown: false,
            carried: true,
            released: false,
            home: true,
            since: Instant::now(),
            preview: None,
        });
        self.ghost_at_home();
        true
    }

    /// O que se tirou de uma projeção ainda não tem destino: é o do computador para onde o rato passar.
    pub(in crate::hub::edgedrop) fn follow_to(&mut self, target: Option<&str>) {
        let Some(to) = target.filter(|to| self.takes_onwards(to)) else { return };
        if let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.home && matches!(offer.load, Load::Beyond { .. })) {
            offer.node = to.into();
        }
    }

    /// Largado deste lado. Na janela de onde saiu só conta a porta; fora dela, o sítio apontado.
    pub(in crate::hub::edgedrop) fn beyond_landed(&mut self, from: &str, batch: u32, spot: Spot) {
        let back = matches!(&spot, Spot::App(aim) if self.seen_through(aim).is_some_and(|node| node == from));
        if !back {
            return self.fetch(from, batch, spot, None);
        }
        let size = self.peers.get(from).map_or((0, 0), |peer| peer.shown_size());
        let pull = self.carry.shown.pull.as_ref().filter(|(node, _)| node == from).map(|(_, pull)| pull);
        let door = self.around_shown(from).into_iter().find(|(side, ..)| pull.is_some_and(|pull| pull.over_door(*side, size)));
        match door {
            Some((.., to)) => self.fetch(from, batch, Spot::Folder(None), to.map(|to| (to, None))),
            None => {
                note("largado na janela de onde saiu, longe de uma porta: fica tudo como estava");
                self.tell_source(from, super::CANCEL, batch);
            }
        }
    }
}
