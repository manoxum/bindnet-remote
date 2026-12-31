//! Uma cópia nova aqui com uma sessão de ecrã aberta: se for uma imagem (captura de ecrã, feita com
//! a ferramenta que for), segue já para os nós dessa sessão. O texto e os ficheiros ficam como estavam.
use super::super::{Event, Hub, Peer};
use super::{News, image};
use crate::clipboard::files::{self, Copied};

impl Hub {
    /// Os nós com uma janela aberta aqui, ou que estão a ver este computador e mandam nele.
    fn screen_sessions(&self) -> Vec<String> {
        let shared = |peer: &Peer| peer.window.is_some() || peer.showing.is_some() && peer.node.drives_me();
        let fits = |(id, peer): &(&String, &Peer)| shared(peer) && image::takes(peer) && peer.connected() && !peer.gated() && !self.session.locks.held(id);
        self.peers.iter().filter(fits).map(|(id, _)| id.clone()).collect()
    }

    pub(in crate::hub) fn clipboard_changed(&mut self) {
        let nodes = self.screen_sessions();
        // Sem sessão nem se lê o que se copiou.
        if nodes.is_empty() {
            return;
        }
        let events = self.events.clone();
        tokio::spawn(async move {
            // Uma cópia que também traz texto (uma folha de cálculo) não é uma captura.
            let Some(Copied::Other(_)) = files::read_any().await else { return };
            let Some(image::Picture::Local(png, mark)) = image::local().await else { return };
            for node in nodes {
                let _ = events.send(Event::Clip { node, news: News::Picture(image::Picture::Local(png.clone(), mark)) });
            }
        });
    }
}
