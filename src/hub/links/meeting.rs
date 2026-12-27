use std::sync::Arc;

use crate::direct::{Rendezvous, Site};
use crate::hub::{Event, Hub};
use crate::link::{Link, Set};
use crate::wire::conn::Secret;

impl Hub {
    /// Por um gateway os dois nós tentam encontrar-se diretamente.
    pub(in crate::hub) fn introduce(&self, gateway: &Arc<Link>, links: &Arc<Set>, secret: Secret) -> Option<Rendezvous> {
        let events = self.events.clone();
        let connected = Box::new(move |link| drop(events.send(Event::Connected(Box::new(link)))));
        let (gateway, links, stun) = (gateway.clone(), links.clone(), self.stun.clone());
        let flows = !gateway.services();
        (gateway.medium.kind == "gateway").then(|| Rendezvous::start(Site { gateway, links, secret, stun, flows, connected }))
    }
}
