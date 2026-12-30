//! Para onde vai o som deste computador: a placa «Bindnet», com as saídas dele e os nós
//! escolhidos ao mesmo tempo, e uma placa por cada nó que sabe tocar.
use std::collections::BTreeMap;

use super::peer::Task;
use super::{Event, Hub, Peer, events};
use crate::ipc::SoundGroup;
use crate::link::Session;
use crate::sound::{Card, Found, Output, group, hear, name_of, outputs};
use crate::wire::frames::{AUDIO, SPEAKER};
use copy::HAS_CARD;

#[derive(Default)]
pub struct Sound {
    wanted: SoundGroup,
    /// A primeira escolha lida é a de antes: não volta a mudar a saída que a pessoa usa agora.
    known: bool,
    /// Usar (ou deixar de usar) a placa «Bindnet» como saída do sistema, por fazer.
    turn: Option<bool>,
    found: Found,
    /// A última saída em uso que não era a placa «Bindnet»: é a ela que se volta.
    before: String,
    /// A placa «Bindnet», e os destinos com que foi aberta.
    group: Option<(Vec<String>, Task)>,
    /// A saída deste computador que toca enquanto ninguém mais pode.
    aside: Option<(String, Task)>,
    /// Um por nó que pode tocar, e as molduras que leva.
    speakers: BTreeMap<String, (u8, Task)>,
}

impl Sound {
    pub fn choose(&mut self, wanted: SoundGroup) {
        if self.known && wanted.turn != self.wanted.turn {
            self.turn = Some(wanted.enabled);
        }
        self.known = true;
        self.wanted = wanted;
    }

    pub fn found(&mut self, found: Found) {
        if !found.current.is_empty() && found.current != group::NAME {
            self.before = found.current.clone();
        }
        self.found = found;
    }

    pub fn outputs(&self) -> &[Output] {
        &self.found.outputs
    }

    fn chosen(&self, node: &str) -> bool {
        self.wanted.nodes.iter().any(|id| id == node)
    }

    /// Sem nada escolhido, a placa «Bindnet» toca em todos os nós.
    fn reaches(&self, node: &str) -> bool {
        self.chosen(node) || self.wanted.nodes.is_empty() && self.wanted.outputs.is_empty()
    }

    /// Como um nó recebe o som. Quem o sabe tocar é sempre uma placa do sistema; como monitor
    /// extra, e sem ser escolhido em «Som», toca-o a janela dele. É uma só placa, para nada sair
    /// a dobrar, e sem ninguém a usar não envia nada.
    pub(super) fn carries(&self, node: &str, peer: &Peer) -> Option<u8> {
        if !self.allows(node) || self.deaf() && peer.window.is_some() {
            return None;
        }
        let (alone, window) = (peer.node.shows_mine() && peer.can_speak(), peer.hears && peer.is_my_monitor());
        match peer.connected() {
            true if alone && (self.chosen(node) || !window) => Some(SPEAKER),
            true if window => Some(AUDIO),
            _ => None,
        }
    }
}

impl Hub {
    /// Este nó está a tocar o som deste computador.
    pub(super) fn speaks_to(&self, node: &str) -> bool {
        self.sound.on() && self.sound.reaches(node) && self.sound.speakers.contains_key(node)
    }

    pub(super) fn watch_outputs(&self) {
        if HAS_CARD {
            tokio::spawn(outputs::watch(events::forward(&self.events, Event::Outputs)));
        }
    }

    /// Depois de qualquer mudança na escolha, nos acordos ou nos canais.
    pub(super) fn place_sound(&mut self) {
        let ready: BTreeMap<&String, (u8, &Peer)> = self.peers.iter().filter_map(|(id, peer)| Some((id, (self.sound.carries(id, peer)?, peer)))).collect();
        self.sound.speakers.retain(|id, (kind, _)| ready.get(id).is_some_and(|(now, _)| now == kind));
        for (id, (kind, peer)) in ready {
            let card = HAS_CARD.then(|| Card { id: id.clone(), name: peer.node.name.clone() });
            let links = peer.links.clone();
            self.sound.speakers.entry(id.clone()).or_insert_with(|| (kind, Task::spawn(hear(card, links, Session::Display, kind))));
        }
        if HAS_CARD {
            self.keep_card();
            self.use_card();
            self.keep_aside();
        }
    }

    /// A placa «Bindnet» está na lista do sistema enquanto houver para onde tocar. Um nó sem
    /// ligação já conta: entra nela quando aparecer, sem a interromper.
    fn keep_card(&mut self) {
        let nodes = self.peers.iter().filter(|(id, peer)| peer.node.shows_mine() && self.sound.reaches(id)).map(|(id, _)| name_of(id));
        let targets: Vec<String> = self.sound.wanted.outputs.iter().cloned().chain(nodes).collect();
        if self.sound.group.as_ref().is_some_and(|(open, _)| *open == targets) {
            return;
        }
        // Largar a anterior primeiro: as duas teriam o mesmo nome.
        self.sound.group = None;
        if !targets.is_empty() {
            self.sound.group = Some((targets.clone(), Task::spawn(group::keep(self.dir.clone(), targets))));
        }
    }

    fn use_card(&mut self) {
        let other = || Some(self.sound.before.clone()).filter(|name| !name.is_empty()).or_else(|| Some(self.sound.outputs().first()?.id.clone()));
        let output = match self.sound.turn {
            Some(true) => self.sound.group.is_some().then(|| group::NAME.to_string()),
            Some(false) if self.sound.on() => other(),
            _ => None,
        };
        self.sound.turn = None;
        if let Some(output) = output {
            tokio::spawn(group::choose(output));
        }
    }

    /// Outro nó toca aqui o som dele: vale pela sessão de ecrã externo.
    pub(super) fn speak(&mut self, node: &str, data: Vec<u8>) {
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.uses_mine()) {
            peer.player.play(data);
            if peer.usage.hear() {
                self.tell(false);
            }
        }
    }
}

mod aside;
mod copy;
#[cfg(test)]
mod tests;
