//! O ícone do visor: a origem manda o da aplicação, uma vez, e quem mostra junta-lhe o do Bindnet.
use crate::appwindow::system::SOURCE;
use crate::hub::{Event, Hub};
use crate::link::Session;
use crate::preview::{self, Preview, Source, badge};
use crate::screen::viewer::{Screen, set_icon};
use crate::wire::frames::VIEW_INFO;

impl Hub {
    /// Na origem, à parte do caminho dos gestos; só a quem disse `window_icons`.
    pub(super) fn send_icon(&self, node: &str, window: isize) {
        let takes = self.peers.get(node).is_some_and(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_icons));
        if !takes || !(SOURCE || cfg!(test)) {
            return;
        }
        let (events, node) = (self.events.clone(), node.to_string());
        tokio::spawn(async move {
            if let Some(preview) = preview::of(Source::Window(window)).await {
                let _ = events.send(Event::Iconed { node, window, preview });
            }
        });
    }

    pub(in crate::hub) fn iconed(&mut self, node: &str, window: isize, preview: Preview) {
        if self.window_share.origin.window_of(node) != Some(Some(window)) {
            return;
        }
        // Na fila de baixo; num canal estreito atrasava os gestos e fica o ícone do Bindnet.
        if let Some(link) = self.peers[node].links.of(Session::Control).filter(|link| link.medium.kind != "bluetooth") {
            link.send_bulk(VIEW_INFO, badge::notice(&preview));
        }
    }

    /// No destino: o ícone que veio (ou nenhum) vai ao visor daquele nó, já com o do Bindnet.
    pub(in crate::hub) fn viewer_icon(&self, node: &str, screen: &Screen, source: Option<Preview>) {
        let icon = badge::compose(source);
        screen.send(VIEW_INFO, &badge::shown(&icon));
        if let Some(peer) = self.peers.get(node) {
            set_icon(&peer.node.name, node, &icon);
        }
    }
}
