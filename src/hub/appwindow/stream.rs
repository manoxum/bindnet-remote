//! A imagem da janela solta para o visor dela, e nunca o ecrã inteiro no seu lugar.
use std::sync::Arc;

use crate::appwindow::log::note;
use crate::appwindow::system::picture;
use crate::hub::Hub;
use crate::hub::screens::follow;
use crate::link::Set;
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

#[cfg(all(not(test), not(target_os = "macos")))]
async fn show(element: String, width: u32, height: u32, request: ViewRequest, links: Arc<Set>) {
    crate::appwindow::stream::stream(element, width, height, request, links).await;
}

/// Os ensaios não capturam nada; no macOS não há origem.
#[cfg(any(test, target_os = "macos"))]
async fn show(_: String, _: u32, _: u32, _: ViewRequest, _: Arc<Set>) {
    std::future::pending().await
}

impl Hub {
    /// `false`: este nó não tem janela nenhuma, e o pedido segue o caminho do ecrã.
    pub(in crate::hub) fn view_window(&mut self, node: &str, request: ViewRequest, agreed: bool) -> bool {
        let Some(window) = self.window_share.origin.window_of(node) else { return false };
        let admitted = self.admits(node);
        let Some(peer) = self.peers.get_mut(node) else { return true };
        // O visor de uma janela só pede a janela: um monitor extra por ele recusa-se sem a largar.
        if request.extend {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { close: true, ..ViewInfo::default() }));
            return true;
        }
        let shown = window.and_then(|window| Some((window, picture(window)?))).filter(|_| agreed && admitted);
        let Some((window, seen)) = shown else {
            note("pedido de imagem da janela recusado (janela acabada ou acordo que já não a cobre)");
            peer.links.send(VIEW_INFO, encode(&ViewInfo { close: true, ..ViewInfo::default() }));
            if let Some(window) = window {
                self.window_lost(window);
            }
            return true;
        };
        peer.links.watch(true);
        // O visor toma a proporção da janela; um antigo no navegador ignora-o.
        peer.links.send(VIEW_INFO, encode(&ViewInfo { width: seen.width, height: seen.height, ..ViewInfo::default() }));
        (peer.windowed, peer.monitor, peer.hears) = (true, false, false);
        // Uma vez por visor: pedir outro tamanho não o volta a mandar.
        let first = peer.showing.take().is_none();
        let work = show(seen.element, seen.width, seen.height, request, peer.links.clone());
        peer.showing = Some(follow(&self.events, node, work));
        if let Some(shared) = self.window_share.shared.as_mut().filter(|shared| shared.window == window) {
            shared.asked = Some(request);
        }
        self.arrange();
        if first {
            self.send_icon(node, window);
        }
        true
    }
}
