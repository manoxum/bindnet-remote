//! A miniatura do que atravessa. Gera-se à parte (nunca no caminho dos gestos), segue uma só vez, na
//! fila de menor prioridade, e só depois de a referência estar no outro computador: antes disso nada
//! do que se arrasta sai daqui.
use super::frame::{PREVIEW, message};
use crate::hub::{Event, Hub};
use crate::link::Session;
use crate::preview::{self, Preview, Source};
use crate::wire::frames::CARRY;

impl Hub {
    pub(super) fn make_preview(&self, node: &str, batch: u32, source: Option<Source>) {
        let takes = self.peers.get(node).is_some_and(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.previews));
        let Some(source) = source.filter(|_| takes) else { return };
        let (events, node) = (self.events.clone(), node.to_string());
        tokio::spawn(async move {
            if let Some(preview) = preview::of(source).await {
                let _ = events.send(Event::Previewed { node, batch, preview });
            }
        });
    }

    pub(in crate::hub) fn previewed(&mut self, node: &str, batch: u32, preview: Preview) {
        if let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.node == node && offer.batch == batch) {
            offer.preview = Some(preview.write());
        }
        self.send_preview();
    }

    pub(super) fn send_preview(&mut self) {
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.shown && offer.preview.is_some()) else { return };
        let Some(link) = self.peers.get(&offer.node).and_then(|peer| peer.links.of(Session::Control)) else { return };
        // Fica guardada: cada vez que volta a atravessar, segue outra vez.
        let data = offer.preview.clone().unwrap_or_default();
        // Num canal estreito atrasava os gestos: fica o ícone do tipo.
        if link.medium.kind != "bluetooth" {
            let mut frame = message(PREVIEW, offer.batch, "");
            frame.extend(data);
            link.send_bulk(CARRY, frame);
        }
    }

    /// Só de quem pode mostrar cá uma referência; guarda-se uma, e o tamanho confere-se antes.
    pub(super) fn preview_arrived(&mut self, node: &str, batch: u32, data: &[u8]) {
        // Do computador projetado, para o que este rato já leva noutro: segue com a referência.
        if let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.load.comes_from(node, Some(batch))) {
            let preview = Preview::read(data);
            offer.preview = preview.as_ref().map(Preview::write);
            if let Some(preview) = preview.filter(|_| offer.home) {
                crate::dropzone::preview(preview);
            }
            return self.send_preview();
        }
        let shown = self.carry.land.ghost.as_ref().is_some_and(|ghost| ghost.node == node && ghost.batch == batch);
        let may = shown || self.pilot.target().as_deref() == Some(node) || self.peers.get(node).is_some_and(|peer| peer.node.drives_me());
        if let Some(preview) = Preview::read(data).filter(|_| may) {
            self.carry.land.preview = Some((node.into(), batch, preview));
            self.show_preview();
        }
    }

    /// Se a referência à vista é a dela, mostra-se.
    pub(super) fn show_preview(&mut self) {
        let Some(ghost) = &self.carry.land.ghost else { return };
        let ours = |(node, batch, _): &mut (String, u32, Preview)| *node == ghost.node && *batch == ghost.batch;
        if let Some((.., preview)) = self.carry.land.preview.take_if(ours) {
            crate::dropzone::preview(preview);
        }
    }
}
