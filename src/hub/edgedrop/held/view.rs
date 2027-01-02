//! O computador que outro mostra num monitor («Projetar neste monitor»), com o rato dele: as portas daqui
//! são as que a grelha dele tem à volta desse monitor, e o que nelas se larga é ele que o encaminha.
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::Instant;

use crate::appwindow::doors::Door;
use crate::appwindow::drag::Dragger;
use crate::hub::Hub;
use crate::hub::edgedrop::frame::{CANCEL, ONWARDS, SEND, SHOWN_WAYS, message, read_ways};
use crate::hub::edgedrop::note::note;
use crate::ipc::{Tell, tell};
use crate::wire::frames::{CARRY, Side};

/// Quanto se espera que quem mostra aceite o que se largou.
const ANSWER: Duration = Duration::from_secs(30);
const NOT_TAKEN: &str = "o computador que mostra este não aceitou os ficheiros";

#[derive(Default)]
pub(in crate::hub::edgedrop) struct View {
    /// Quem mostra este computador, e as portas que a grelha dele lhe dá.
    ways: Option<(String, Vec<(Side, String)>)>,
    /// De quem são as portas à vista agora.
    owner: Option<String>,
    /// Largado numa delas, à espera do sim.
    asked: Option<(String, u32, Vec<PathBuf>, Instant)>,
}

impl Hub {
    /// Quem mexe agora neste computador a partir do monitor onde o mostra, se disse as suas portas.
    fn viewed_by(&self) -> Option<&str> {
        let (node, _) = self.carry.view.ways.as_ref()?;
        let peer = self.peers.get(node)?;
        let shown = peer.showing.is_some() && peer.usage.shown_projected && peer.node.drives_me();
        (shown && peer.is_steering_me() && peer.entered_by.is_none() && !self.room.crowded()).then_some(node)
    }

    /// As portas dele: no monitor que se lhe mostra, o principal.
    pub(in crate::hub::edgedrop) fn view_doors(&self) -> Vec<Door> {
        let Some((_, ways)) = self.carry.view.ways.as_ref().filter(|_| self.viewed_by().is_some()) else { return vec![] };
        let on = self.monitors.iter().find(|monitor| monitor.primary).map(|monitor| monitor.area());
        ways.iter().map(|(side, name)| Door { side: *side, name: name.clone(), on }).collect()
    }

    /// Quem leva com ele o que arrasta até uma das suas portas, se souber recebê-lo por referência.
    pub(in crate::hub::edgedrop) fn view_taker(&self, side: Side, dragger: &Dragger) -> Option<String> {
        let node = self.viewed_by().filter(|node| *dragger == Dragger::Node(node.to_string()))?;
        let open = self.carry.view.ways.as_ref().is_some_and(|(_, ways)| ways.iter().any(|way| way.0 == side));
        let able = self.peers.get(node).is_some_and(|peer| peer.takes_out() && peer.accepts_files()) && crate::dropzone::can_take();
        (open && able).then(|| node.to_string())
    }

    pub(in crate::hub::edgedrop) fn note_viewer(&mut self) {
        self.carry.view.owner = self.viewed_by().map(str::to_string);
    }

    /// Começou a mexer: as portas têm de estar prontas antes de ele carregar no botão, sem esperar pelo segundo.
    pub(in crate::hub::edgedrop) fn view_moves(&mut self, node: &str) {
        if self.carry.view.owner.as_deref() != Some(node) && self.viewed_by() == Some(node) {
            self.aim_drops();
        }
    }

    /// `true`: era com isto.
    pub(in crate::hub::edgedrop) fn view_answered(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if kind == SHOWN_WAYS {
            if let Some((_, _, ways)) = read_ways(data).filter(|_| self.peers.get(node).is_some_and(|peer| peer.node.drives_me())) {
                let other = self.carry.view.ways.as_ref().is_some_and(|(from, _)| from != node);
                if !(other && ways.is_empty()) {
                    self.carry.view.ways = Some((node.into(), ways)).filter(|(_, ways)| !ways.is_empty());
                    self.aim_drops();
                }
            }
            return true;
        }
        let ours = |asked: &mut (String, u32, Vec<PathBuf>, Instant)| matches!(kind, SEND | CANCEL) && asked.0 == node && data == asked.1.to_be_bytes();
        let Some((_, batch, paths, _)) = self.carry.view.asked.take_if(ours) else { return false };
        if kind == CANCEL || !self.carry_files(node, paths, batch) {
            not_taken(node);
        }
        true
    }

    /// Largado numa porta que é dele. `true`: tratado.
    pub(in crate::hub::edgedrop) fn dropped_in_view(&mut self, side: Side, dragger: &Dragger, paths: &[PathBuf]) -> bool {
        let Some(node) = self.viewed_by().map(str::to_string).filter(|node| *dragger == Dragger::Node(node.clone())) else { return false };
        let open = self.carry.view.ways.as_ref().is_some_and(|(_, ways)| ways.iter().any(|way| way.0 == side));
        if !open {
            note("largado na projeção por uma borda sem destino na grelha de quem mostra");
            return true;
        }
        let batch = getrandom::u32().unwrap_or_default();
        let Some(peer) = self.peers.get_mut(&node).filter(|peer| self.carry.view.asked.is_none() && peer.takes_carries() && peer.accepts_files()) else {
            not_taken(&node);
            return true;
        };
        note("largado na projeção: pergunta-se a quem mostra se o encaminha");
        let mut ask = message(ONWARDS, batch, "");
        ask.push(side as u8);
        peer.links.send(CARRY, ask);
        self.carry.view.asked = Some((node, batch, paths.to_vec(), Instant::now()));
        true
    }

    pub(in crate::hub::edgedrop) fn view_tick(&mut self) {
        if let Some((node, ..)) = self.carry.view.asked.take_if(|asked| asked.3.elapsed() > ANSWER) {
            not_taken(&node);
        }
    }

    pub(in crate::hub::edgedrop) fn view_gone(&mut self, node: &str) {
        self.carry.view.ways.take_if(|ways| ways.0 == node);
        if self.carry.view.asked.take_if(|asked| asked.0 == node).is_some() {
            not_taken(node);
        }
    }
}

fn not_taken(node: &str) {
    note("largado na projeção, mas quem mostra não o aceitou; nada foi enviado");
    tell(&Tell::Dropped { node, sent: true, error: NOT_TAKEN.into(), path: String::new(), name: String::new(), items: 0, size: 0 });
}
