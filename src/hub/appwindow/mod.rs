//! A janela solta vista do centro: quem a pode receber, a que nó vai, e quando acaba.
use std::time::Duration;

use tokio::time::Instant;

use super::Hub;
use crate::appwindow::drag::Dragger;
use crate::appwindow::log::note;
use crate::appwindow::origin::{Gate, Origin};
use crate::appwindow::protocol::Arrivals;
use crate::appwindow::system::{self, Mark, Target};
use crate::wire::frames::{Side, VIEW_INFO, read_enter};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

mod destination;
mod drag;
mod gestures;
mod lift;
mod source;
mod stream;
#[cfg(test)]
pub use drag::SEEN_THERE;

/// O outro abre o visor e pede a imagem bem antes disto; se não, recusou ou não conseguiu.
const NEVER_ASKED: Duration = Duration::from_secs(20);

/// A janela daqui que está solta.
struct Shared {
    window: isize,
    target: Target,
    _mark: Mark,
    since: Instant,
    /// O último pedido de imagem: recomeça-se quando a janela muda de tamanho.
    asked: Option<ViewRequest>,
}

#[derive(Default)]
pub(super) struct State {
    origin: Origin,
    arrivals: Arrivals,
    shared: Option<Shared>,
    /// De quem é o arrasto em curso ou o último.
    dragger: Dragger,
    /// O último registo das bordas que recebem, para só repetir quando muda.
    aimed: String,
    /// Porque é que a última janela não passou, para o painel o dizer.
    notice: &'static str,
    /// A janela cujo esqueleto foi largado no nó: passa quando o sistema a tiver.
    lifted: Option<lift::Lifted>,
}

impl Hub {
    /// O que o acordo e o HELLO dizem deste nó, agora.
    fn gate(&self, node: &str) -> Gate {
        let Some(peer) = self.peers.get(node).filter(|peer| peer.connected()) else { return Gate::default() };
        let shows_windows = peer.greeting.as_ref().is_some_and(|greeting| greeting.can.windows);
        Gate { controls_me: peer.node.drives_me(), screen: peer.node.screen, shows_windows }
    }

    pub(in crate::hub) fn may_receive(&self, node: &str) -> bool {
        let gate = self.gate(node);
        gate.controls_me && gate.screen && gate.shows_windows
    }

    /// Que nó está para lá de cada borda: primeiro quem entrou por ela, depois a grelha.
    pub(in crate::hub) fn window_sides(&self) -> Vec<(Side, String)> {
        let entered = self.peers.values().filter_map(|peer| Some((peer.entered_by?, peer.node.id.clone())));
        let mut sides: Vec<(Side, String)> = entered.chain(self.pilot.neighbours(&self.peers)).collect();
        sides.retain(|(_, node)| self.may_receive(node));
        sides
    }

    /// Diz ao sistema em que bordas largar uma janela a entrega.
    pub(super) fn aim_windows(&mut self) {
        let mut sides: Vec<Side> = vec![];
        for (side, _) in self.window_sides() {
            if !sides.contains(&side) {
                sides.push(side);
            }
        }
        self.report_targets(&sides);
        system::lifts(self.lift_sides());
        system::targets(sides);
    }

    pub(super) fn entered_through(&mut self, node: &str, data: &[u8]) {
        let side = read_enter(data).map(|(side, ..)| side);
        if let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.entered) {
            peer.entered_by = side;
            self.aim_windows();
            self.aim_drops();
        }
    }

    /// Ele fechou o visor, ou perdeu-se a ligação ou o acordo: não fica nada.
    pub(super) fn end_window(&mut self, node: &str) {
        if self.window_share.origin.window_of(node).is_none() {
            return;
        }
        self.release_window(node);
        self.window_share.origin.end(node);
        self.window_share.shared = None;
        if let Some(peer) = self.peers.get_mut(node)
            && std::mem::take(&mut peer.windowed)
        {
            peer.showing = None;
            peer.links.watch(peer.window.is_some());
        }
    }

    /// Larga o que estava premido na janela.
    pub(super) fn release_window(&mut self, node: &str) {
        if self.window_share.origin.window_of(node).is_some()
            && let Some(shared) = &mut self.window_share.shared
        {
            shared.target.release();
        }
    }

    /// Depois de qualquer mudança: um acordo que deixou de o cobrir acaba a janela já.
    pub(super) fn check_window(&mut self) {
        let nodes: Vec<String> = self.peers.keys().filter(|node| self.window_share.origin.window_of(node).is_some()).cloned().collect();
        for node in nodes {
            if !self.may_receive(&node) {
                note("acabou: o acordo ou a ligação deixaram de a cobrir");
                self.close_viewer(&node);
                self.let_go(&node);
                self.end_window(&node);
            } else if let Some(shared) = self.window_share.shared.as_ref().filter(|shared| shared.asked.is_none() && shared.since.elapsed() > NEVER_ASKED) {
                note("o outro nó não abriu o visor a tempo (recusou ou falhou)");
                self.window_lost(shared.window);
            }
        }
        self.clear_notice();
        self.aim_windows();
        self.aim_drops();
    }

    fn close_viewer(&mut self, node: &str) {
        if let Some(peer) = self.peers.get(node).filter(|peer| peer.windowed) {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { close: true, ..ViewInfo::default() }));
        }
    }
}
