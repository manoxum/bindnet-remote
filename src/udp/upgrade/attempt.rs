//! Uma tentativa de abrir o canal por UDP: portas e chaves trocadas pelo TCP, e o encontro.
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::{Ends, Inbox, next};
use crate::link::{Link, Set};
use crate::udp::keys::Own;
use crate::udp::offer::Offer;
use crate::udp::run::run;
use crate::udp::session::{Session, meet};
use crate::udp::socket::{Wire, open};
use crate::wire::frames::{UDP_ANSWER, UDP_OFFER};
use crate::wire::messages::encode;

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
        self.tcp.send(UDP_OFFER, encode(&Offer::new(socket.local_addr()?.port(), &own.public)));
        let answer = timeout(PATIENCE, next(waiting, UDP_ANSWER)).await.context("o outro nó não respondeu")?.context("canal fechado")?;
        self.meet(socket, own, &answer, true).await
    }

    pub async fn answer(&self, offer: &[u8]) -> Result<Session> {
        let (socket, own) = (self.open()?, Own::new()?);
        self.tcp.send(UDP_ANSWER, encode(&Offer::new(socket.local_addr()?.port(), &own.public)));
        self.meet(socket, own, offer, false).await
    }

    fn open(&self) -> Result<UdpSocket> {
        let scope = if let SocketAddr::V6(v6) = self.ends.0 { v6.scope_id() } else { 0 };
        Ok(open(self.ends.0.ip(), scope)?)
    }

    async fn meet(&self, socket: UdpSocket, own: Own, theirs: &[u8], dial: bool) -> Result<Session> {
        let (port, key) = Offer::read(theirs)?;
        // O endereço é o do canal TCP, nunca um que venha na mensagem.
        let mut remote = self.ends.1;
        remote.set_port(port);
        let wire = Wire::new(socket, remote).await?;
        let rtt = self.tcp.measured().unwrap_or(Duration::from_millis(100));
        let session = meet(wire, remote, &own, key, dial, rtt).await?;
        ensure!(self.tcp.alive(), "o canal TCP fechou entretanto");
        Ok(session)
    }

    /// Junta o canal aos outros e serve-o até cair.
    pub async fn join(&self, session: Session) {
        let link = Link::over_udp(&self.tcp);
        // Um acordo revogado entre o encontro e aqui fechou o canal TCP: este não pode ficar.
        if !self.links.add(link.clone()) || !self.tcp.alive() {
            return link.close();
        }
        eprintln!("{}: imagem e controle por UDP", link.medium.name);
        let guard = Close(link.clone());
        run(&link, session, |kind, data| self.inbox.receive(&link, kind, data)).await;
        drop(guard);
        self.inbox.closed();
    }
}

/// Largada a meio, a sessão não pode deixar um canal que já não leva nada.
struct Close(Arc<Link>);

impl Drop for Close {
    fn drop(&mut self) {
        self.0.close();
    }
}
