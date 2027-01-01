//! Deste lado onde a aplicação corre: o que o sistema conta sobre a janela arrastada e solta.
use tokio::time::Instant;

use super::Shared;
use crate::appwindow::log::note;
use crate::appwindow::protocol::Open;
use crate::appwindow::system::{Mark, Moved, Target, picture};
use crate::hub::Hub;
use crate::wire::frames::{Side, VIEW_INFO, WINDOW_OPEN};
use crate::wire::messages::{ViewInfo, encode};

impl Hub {
    pub(in crate::hub) fn window_moved(&mut self, moved: Moved) {
        // Largado ou empurrado num monitor, o destino é o vizinho desse monitor: o da porta que se viu.
        if let Some(at) = crate::appwindow::doors::spot() {
            self.pilot.pointed(at);
        }
        match moved {
            Moved::Started { injected } => self.drag_started(injected),
            Moved::Dropped { window, sides, injected } => self.window_dropped(window, &sides, injected),
            Moved::Landed { window, at, injected } => self.window_landed(window, at, injected),
            Moved::Mirror { title, sides, injected } => self.mirror_dropped(&title, &sides, injected),
            Moved::Lost(window) => self.window_lost(window),
            Moved::Resized(window) => self.window_resized(window),
            Moved::Held(side) => self.edge_held(side),
            Moved::Files { side, paths } => self.edge_dropped(side, paths),
            Moved::Pushed { window, side, injected } => self.window_pushed(window, side, injected),
        }
    }

    /// A janela é a que o sistema disse; o destino depende de quem a arrastou (ver `drag`).
    pub(in crate::hub) fn window_dropped(&mut self, window: isize, sides: &[Side], injected: bool) {
        // Quem já vê este ecrã tem o visor ocupado: recusava o segundo.
        // Sem borda é a que se pediu ao sistema; numa borda, um pedido anterior que falhou não conta.
        let asked = self.lifted_to(window).filter(|_| sides.is_empty());
        let Some(node) = asked.or_else(|| self.receiver_of(sides, injected)) else { return };
        let gate = self.gate(&node);
        if !self.window_share.origin.start(&node, window, gate) {
            return note("já há uma janela solta, ou o acordo não chega");
        }
        let Some(seen) = picture(window) else {
            self.window_share.origin.end(&node);
            return note("a janela largada já não se pode apanhar");
        };
        self.window_share.notice = "";
        self.window_share.shared =
            Some(Shared { window, target: Target::new(window), _mark: Mark::new(window, &self.peers[&node].node.name), since: Instant::now(), asked: None });
        let open = Open { width: seen.width, height: seen.height, title: seen.title, granted: false };
        self.peers[&node].links.send(WINDOW_OPEN, open.encode());
        note(&format!("uma janela daqui passou para «{}»", self.peers[&node].node.name));
    }

    /// Fechada, minimizada ou puxada de volta: o visor dele fecha-se, e o que ainda vier cai.
    pub(in crate::hub) fn window_lost(&mut self, window: isize) {
        let Some(node) = self.window_share.origin.lost(window) else { return };
        note("a janela solta voltou a ser só daqui");
        let asked = self.window_share.shared.take().is_some_and(|shared| shared.asked.is_some());
        self.let_go(&node);
        self.end_loan(&node);
        self.check_move();
        if let Some(peer) = self.peers.get_mut(&node) {
            if std::mem::take(&mut peer.windowed) {
                peer.showing = None;
                peer.links.watch(peer.window.is_some());
            }
            // Sem pedido dele não há visor nosso para fechar: podia fechar outro que tenha.
            if asked {
                peer.links.send(VIEW_INFO, encode(&ViewInfo { close: true, ..ViewInfo::default() }));
            }
        }
    }

    pub(in crate::hub) fn window_resized(&mut self, window: isize) {
        let request = self.window_share.shared.as_ref().filter(|shared| shared.window == window).and_then(|shared| shared.asked);
        let node = self.peers.iter().find(|(id, peer)| peer.windowed && self.window_share.origin.window_of(id) == Some(Some(window)));
        if let (Some(request), Some(node)) = (request, node.map(|(id, _)| id.clone())) {
            self.view_window(&node, request, true);
        }
    }
}
