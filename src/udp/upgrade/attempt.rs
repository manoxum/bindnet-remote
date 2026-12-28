//! Uma tentativa de abrir o canal por UDP: portas e chaves trocadas pelo TCP, e o encontro.
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use bindnet_p2p::near::offer::Offer;
use bindnet_p2p::near::run;
use bindnet_p2p::near::session::{Session, meet};
use bindnet_p2p::near::socket::Wire;
use bindnet_p2p::quic::keys::Own;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::{Ends, Inbox, next};
use crate::direct::Guard;
use crate::link::{Link, Set};
use crate::udp::socket::open;
use crate::wire::frames::{UDP_ANSWER, UDP_OFFER};

const PATIENCE: Duration = Duration::from_secs(3);

pub struct Attempt<I> {
    pub tcp: Arc<Link>,
    pub ends: Ends,
    pub links: Arc<Set>,
    pub inbox: Arc<I>,
}

impl<I: Inbox> Attempt<I> {
    pub async fn call(&self, waiting: &mut UnboundedReceiver<(u8, Vec<u8>)>) -> Result<Session> {
        let (socket, own) = (self.open()?, Own::new()?);
        self.tcp.send(UDP_OFFER, Offer::new(socket.local_addr()?.port(), &own.public).encode());
        let answer = timeout(PATIENCE, next(waiting, UDP_ANSWER)).await.context("o outro nó não respondeu")?.context("canal fechado")?;
        self.meet(socket, own, &answer, true).await
    }

    pub async fn answer(&self, offer: &[u8]) -> Result<Session> {
        let (socket, own) = (self.open()?, Own::new()?);
        self.tcp.send(UDP_ANSWER, Offer::new(socket.local_addr()?.port(), &own.public).encode());
        self.meet(socket, own, offer, false).await
    }

    fn open(&self) -> Result<UdpSocket> {
        let scope = if let SocketAddr::V6(v6) = self.ends.0 { v6.scope_id() } else { 0 };
        Ok(open(self.ends.0.ip(), &self.ends.1.ip(), scope)?)
    }

    async fn meet(&self, socket: UdpSocket, own: Own, theirs: &[u8], dial: bool) -> Result<Session> {
        let (port, key) = Offer::read(theirs)?;
        // O endereço é o do canal TCP, nunca um que venha na mensagem.
        let mut remote = self.ends.1;
        remote.set_port(port);
        let wire = Wire::new(socket, remote).await?;
        let rtt = self.tcp.measured().unwrap_or(Duration::from_millis(100));
        let session = meet(wire, remote, own, key, dial, rtt).await?;
        ensure!(self.tcp.alive(), "o canal TCP fechou entretanto");
        Ok(session)
    }

    /// Junta o canal aos outros e serve-o até cair.
    pub async fn join(&self, session: Session) {
        serve(&self.tcp, session, &self.links, &self.inbox).await;
    }
}

/// Junta aos canais de um nó o de UDP ao lado de `tcp`, e serve-o até cair.
pub async fn serve<I: Inbox>(tcp: &Arc<Link>, session: Session, links: &Set, inbox: &Arc<I>) {
    let link = Link::over_udp(tcp);
    // Um acordo revogado entre o encontro e aqui fechou o canal TCP: este não pode ficar.
    if !links.add(link.clone()) || !tcp.alive() {
        return link.close();
    }
    eprintln!("{}: imagem e controle por UDP", link.medium.name);
    let told = inbox.clone();
    let guard = Guard::new(link.clone(), move || told.closed());
    run(&*link, session, |kind, data| inbox.receive(&link, kind, data)).await;
    drop(guard);
    inbox.closed();
}
