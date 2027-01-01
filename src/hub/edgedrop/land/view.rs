//! Quem mostra outro computador num monitor seu: diz-lhe que portas há à volta desse monitor na grelha
//! daqui e, quando este rato larga ficheiros numa, recebe-os ou passa-os ao computador que lá está.
use std::collections::BTreeMap;

use super::pull::Pull;
use crate::dropzone::Spot;
use crate::hub::Hub;
use crate::hub::clipboard::Whole;
use crate::hub::edgedrop::frame::{CANCEL, ONWARDS, SEND, SHOWN_WAYS, message, ways_message};
use crate::hub::edgedrop::note::note;
use crate::hub::pilot::Way;
use crate::wire::frames::{CARRY, Side};

#[derive(Default)]
pub(in crate::hub::edgedrop) struct Shown {
    /// As últimas portas ditas a cada nó.
    told: BTreeMap<String, Vec<(Side, String)>>,
    pull: Option<(String, Pull)>,
    /// O lote que, ao chegar, segue para outro nó.
    onward: Option<(String, u32, String)>,
}

impl Hub {
    /// O que há de cada lado do monitor que mostra `node`: o nome e o nó (`None`: este computador).
    fn around_shown(&self, node: &str) -> Vec<(Side, String, Option<String>)> {
        let found = self.pilot.around_shown(&self.peers, node).into_iter().filter_map(|(side, way)| {
            let (Way::Home(Some(to)) | Way::Node(to)) = way else { return Some((side, self.name.clone(), None)) };
            let peer = self.peers.get(&to).filter(|_| to != node && self.takes_onwards(&to))?;
            Some((side, peer.node.name.clone(), Some(to)))
        });
        found.collect()
    }

    pub(in crate::hub::edgedrop) fn tell_shown_ways(&mut self) {
        let shown: Vec<String> = self.projected.values().chain(self.carry.shown.told.keys()).cloned().collect();
        for node in shown {
            let knows = |peer: &&crate::hub::Peer| {
                peer.connected()
                    && peer.node.is_mine_to_control()
                    && peer.accepts_files()
                    && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.shown_ways)
            };
            let able = self.peers.get(&node).filter(knows).is_some();
            let ways: Vec<_> = if able { self.around_shown(&node).into_iter().map(|(side, name, _)| (side, name)).collect() } else { vec![] };
            if self.carry.shown.told.get(&node).map_or(ways.is_empty(), |told| *told == ways) {
                continue;
            }
            if let Some(peer) = self.peers.get_mut(&node).filter(|peer| peer.connected()) {
                let mut data = ways_message(0, None, &ways);
                data[0] = SHOWN_WAYS;
                peer.links.send(CARRY, data);
            }
            self.carry.shown.told.insert(node, ways);
        }
        self.carry.shown.told.retain(|_, ways| !ways.is_empty());
    }

    /// Cada gesto deste rato dentro da janela que mostra o nó.
    pub(in crate::hub) fn pull_follows(&mut self, node: &str, kind: u8, data: &[u8]) {
        if self.carry.shown.pull.as_ref().is_none_or(|(from, _)| from != node) {
            self.carry.shown.pull = Some((node.into(), Pull::default()));
        }
        if let Some((_, pull)) = &mut self.carry.shown.pull {
            pull.follow(kind, data);
        }
    }

    /// O nó diz que este rato lá largou ficheiros numa porta. Só se acredita se daqui se largou mesmo um
    /// arrasto nessa porta: senão um nó controlado punha cá, ou noutro, o que quisesse.
    pub(in crate::hub::edgedrop) fn onwards_asked(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if kind != ONWARDS {
            return false;
        }
        let Some((batch, &[side])) = data.split_at_checked(4) else { return true };
        let (batch, side) = (u32::from_be_bytes(batch.try_into().unwrap_or_default()), Side::from_byte(side));
        let size = self.peers.get(node).map_or((0, 0), |peer| peer.shown_size());
        let dragged = side.is_some_and(|side| self.carry.shown.pull.as_mut().is_some_and(|(from, pull)| from == node && pull.dropped_at(side, size)));
        let way = self.around_shown(node).into_iter().find(|way| Some(way.0) == side);
        let busy = !self.carry.land.waiting.is_empty() || self.carry.land.ghost.is_some();
        let open = self.peers.get(node).is_some_and(|peer| peer.window.is_some() && peer.node.is_mine_to_control() && peer.node.clipboard_files);
        let Some(peer) = self.peers.get_mut(node) else { return true };
        let Some((_, _, to)) = way.filter(|_| dragged && open && !busy) else {
            note("largado num nó que aqui se mostra, mas recusado (sem arrasto daqui, sem destino, ou outro a meio)");
            peer.links.send(CARRY, message(CANCEL, batch, ""));
            return true;
        };
        note(if to.is_some() {
            "largado num nó que aqui se mostra: recebe-se para o passar a outro"
        } else {
            "largado num nó que aqui se mostra: recebe-se"
        });
        peer.clip.inbound.expect(batch, false);
        self.carry.awaits(node, batch, Spot::Folder(None));
        self.carry.shown.onward = to.map(|to| (node.into(), batch, to));
        peer.links.send(CARRY, message(SEND, batch, ""));
        true
    }

    /// Chegou inteiro. Devolve-o se era para ficar aqui.
    pub(in crate::hub) fn pass_onwards(&mut self, node: &str, whole: Whole) -> Option<Whole> {
        let Some((.., to)) = self.carry.shown.onward.take_if(|onward| onward.0 == node && onward.1 == whole.batch) else { return Some(whole) };
        // Entretanto o acordo ou a ligação podem ter mudado: então fica nas Transferências, não se perde.
        if !self.takes_onwards(&to) {
            note("o destino já não recebe ficheiros: ficam neste computador");
            return Some(whole);
        }
        self.forward_files(node, &to, whole);
        None
    }

    pub(in crate::hub::edgedrop) fn shown_gone(&mut self, node: &str) {
        self.carry.shown.told.remove(node);
        self.carry.shown.onward.take_if(|onward| onward.0 == node);
    }
}
