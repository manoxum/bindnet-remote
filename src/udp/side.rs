use std::time::Duration;

use bindnet_p2p::near::{Frame, Side};

use crate::link::Link;

impl Side for Link {
    async fn urgent(&self, full: bool) -> Frame {
        self.queue.urgent(full).await
    }

    async fn heavy(&self) -> Frame {
        self.queue.heavy().await
    }

    async fn superseded(&self) {
        self.queue.superseded().await;
    }

    fn carried(&self, kind: u8, data: &[u8]) {
        Link::carried(self, kind, data);
    }

    fn moved(&self, bytes: usize) {
        Link::moved(self, bytes);
    }

    fn arrived(&self, kind: u8, data: Vec<u8>, receive: &mut impl FnMut(u8, Vec<u8>)) {
        Link::arrived(self, kind, data, receive);
    }

    fn patience(&self) -> Duration {
        Link::patience(self)
    }

    async fn closing(&self) {
        Link::closing(self).await;
    }

    async fn ping(&self) {
        Link::ping(self).await;
    }

    fn ended(&self) {
        Link::ended(self);
    }
}
