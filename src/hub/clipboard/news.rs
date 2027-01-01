//! O que se soube da área de transferência: daqui ou a chegar de um nó.
use super::{News, incoming, outgoing};
use crate::dropzone::Spot;
use crate::hub::Hub;

impl Hub {
    pub fn clip_news(&mut self, node: &str, news: News) {
        if self.chain_news(node, &news) {
            return;
        }
        let news = match news {
            News::Picture(picture) => return self.picture(node, picture),
            other => other,
        };
        let dir = self.dir.clone();
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.clipboard_files && !peer.node.mobile) else { return };
        match news {
            News::Local(paths) => outgoing::look(&self.events, node, paths),
            News::Picture(_) | News::Written | News::Overdue | News::Answered => {}
            News::Marked(paths, mark) => {
                peer.clip.pictures = Default::default();
                if outgoing::offer(peer, &dir, paths, mark) {
                    self.paid(node);
                }
            }
            // Compara-se com o que havia ao pedir: o copiado depois do pedido não se perde.
            News::Started(batch) => peer.clip.before = peer.clip.baseline().map(|before| (batch, before)),
            News::Arrived(whole) if whole.carried => match self.carry.expects(node, whole.batch) {
                Some(spot) => {
                    if let Some(whole) = self.pass_onwards(node, whole) {
                        incoming::keep_at(whole, dir, node.to_string(), spot, self.events.clone());
                    }
                }
                None => self.landed(node, whole.batch, whole.tops()),
            },
            News::Arrived(whole) if whole.dropped => incoming::keep_at(whole, dir, node.to_string(), Spot::default(), self.events.clone()),
            News::Arrived(whole) => {
                let done = self.written(node);
                let Some(peer) = self.peers.get_mut(node) else { return };
                let Some((_, before)) = peer.clip.before.take().filter(|(batch, _)| *batch == whole.batch) else {
                    return whole.discard();
                };
                // O que veio dele passa a ser o copiado aqui: o texto igual ao de antes volta a valer.
                peer.clip.text.clear();
                peer.clip.pictures = Default::default();
                tokio::spawn(async move {
                    if incoming::publish(whole, before).await {
                        done();
                    }
                });
            }
        }
    }
}
