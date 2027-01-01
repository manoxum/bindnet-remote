//! A janela solta vista do centro: quem a pode receber, a que nó vai, e quando acaba.
use std::time::Duration;

use tokio::time::Instant;

use super::Hub;
use crate::appwindow::drag::Dragger;
use crate::appwindow::log::note;
use crate::appwindow::origin::Origin;
use crate::appwindow::protocol::Arrivals;
use crate::appwindow::system::{self, Mark, Target};
use crate::wire::frames::{Side, VIEW_INFO, read_enter};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

mod destination;
mod drag;
mod gate;
mod gestures;
mod icon;
mod lift;
mod mirror;
mod moving;
mod onto;
mod source;
mod stream;
#[cfg(test)]
pub use moving::{NOT_LINKED, REFUSED};
#[cfg(test)]
pub use {drag::SEEN_THERE, onto::NOT_AGREED};

/// O outro abre o visor e pede a imagem bem antes disto; se não, recusou ou não conseguiu.
const NEVER_ASKED: Duration = Duration::from_secs(10);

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
    moves: moving::Moves,
}

impl Hub {
    /// Diz ao sistema em que bordas largar uma janela a entrega.
    pub(super) fn aim_windows(&mut self) {
        let mut sides: Vec<Side> = vec![];
        for (side, _) in self.window_sides().into_iter().chain(self.mirror_sides()) {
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
        self.drop_move_of(node);
        if self.window_share.origin.window_of(node).is_none() {
            return;
        }
        self.release_window(node);
        self.window_share.origin.end(node);
        self.window_share.shared = None;
        self.end_loan(node);
        if let Some(peer) = self.peers.get_mut(node)
            && std::mem::take(&mut peer.windowed)
        {
            peer.showing = None;
            peer.links.watch(peer.window.is_some());
        }
    }

    /// A janela daqui que está solta volta já a ser só daqui, e o que esperava por ela esquece-se.
    pub(in crate::hub) fn return_windows(&mut self) {
        self.window_share.lifted = None;
        if let Some(window) = self.window_share.shared.as_ref().map(|shared| shared.window) {
            self.window_lost(window);
        }
    }

    /// Este nó não tem aqui nenhuma janela solta.
    #[cfg(test)]
    pub(in crate::hub) fn gate_is_free(&self, node: &str) -> bool {
        self.window_share.origin.window_of(node).is_none()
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
        self.check_move();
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
