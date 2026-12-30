//! O que se soube da área de transferência: daqui ou a chegar de um nó.
use super::{News, incoming, outgoing};
use crate::clipboard::files;
use crate::hub::Hub;

impl Hub {
    pub fn clip_news(&mut self, node: &str, news: News) {
        let news = match news {
            News::Picture(picture) => return self.picture(node, picture),
            other => other,
        };
        let dir = self.dir.clone();
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.clipboard_files && !peer.node.mobile) else { return };
        match news {
            News::Local(paths) => outgoing::look(&self.events, node, paths),
            News::Picture(_) => {}
            News::Marked(paths, mark) => {
                peer.clip.pictures = Default::default();
                outgoing::offer(peer, &dir, paths, mark);
            }
            News::Started(batch) => peer.clip.before = Some((batch, tokio::spawn(files::read_any()))),
            News::Arrived(whole) if whole.carried => match self.carry.expects(node, whole.batch) {
                Some(spot) => drop(tokio::spawn(incoming::keep(whole, dir, node.to_string(), spot))),
                None => self.landed(node, whole.batch, whole.tops()),
            },
            News::Arrived(whole) if whole.dropped => drop(tokio::spawn(incoming::keep(whole, dir, node.to_string(), None))),
            News::Arrived(whole) => {
                let Some((_, before)) = peer.clip.before.take().filter(|(batch, _)| *batch == whole.batch) else { return };
                // O que veio dele passa a ser o copiado aqui: o texto igual ao de antes volta a valer.
                peer.clip.text.clear();
                peer.clip.pictures = Default::default();
                tokio::spawn(incoming::publish(whole, before));
            }
        }
    }
}
