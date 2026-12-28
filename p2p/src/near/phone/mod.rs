//! O canal por UDP do lado do app: molduras a entrar e a sair por fios que esperam parados.
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;

use super::offer::Offer;
use super::session::{Session, meet};
use super::socket::Wire;
use super::{Frame, Side, run};
use crate::home::{self, User};
use crate::quic::keys::Own;
use lanes::Lanes;

mod lanes;
#[cfg(test)]
mod tests;

/// Um pouco mais do que o encontro espera pelo outro lado.
const PATIENCE: Duration = Duration::from_secs(6);

pub struct Phone {
    lanes: Arc<Lanes>,
    offer: Vec<u8>,
    start: Mutex<Option<(UdpSocket, Own)>>,
}

impl Phone {
    /// `socket`: já preso à rede por onde passa o canal TCP. `patience`: silêncio ao fim do qual se dá por caído.
    pub fn open(socket: UdpSocket, patience: Duration) -> Result<Phone> {
        socket.set_nonblocking(true)?;
        let own = Own::new()?;
        let offer = Offer::new(socket.local_addr()?.port(), &own.public).encode();
        Ok(Phone { lanes: Arc::new(Lanes::new(patience)), offer, start: Mutex::new(Some((socket, own))) })
    }

    /// O que segue pelo canal TCP autenticado.
    pub fn offer(&self) -> &[u8] {
        &self.offer
    }

    /// Encontra o computador, no endereço do canal TCP; `false` se por UDP não se chega lá.
    pub fn connect(&self, answer: &[u8], mut remote: SocketAddr, rtt: Duration) -> bool {
        let (Ok((port, theirs)), Some((socket, own))) = (Offer::read(answer), self.start.lock().unwrap().take()) else { return false };
        // O socket do Java é das duas famílias: por ele, um endereço IPv4 escreve-se à maneira do IPv6.
        if let (IpAddr::V4(ip), Ok(SocketAddr::V6(_))) = (remote.ip(), socket.local_addr()) {
            remote.set_ip(ip.to_ipv6_mapped().into());
        }
        remote.set_port(port);
        let user: Arc<dyn User> = self.lanes.clone();
        home::watch(Arc::downgrade(&user));
        let ((reply, answer), lanes) = (sync_channel(1), self.lanes.clone());
        let work = home::spawn(async move {
            let found: Result<Session> = async {
                let wire = Wire::new(tokio::net::UdpSocket::from_std(socket)?, remote).await?;
                meet(wire, remote, own, theirs, true, rtt).await
            }
            .await;
            let _ = reply.send(found.is_ok());
            if let Ok(session) = found {
                run(&*lanes, session, |_, _| ()).await;
            }
            lanes.ended();
        });
        work.is_some() && answer.recv_timeout(PATIENCE).unwrap_or(false)
    }

    pub fn send(&self, frame: Frame, heavy: bool) -> bool {
        self.lanes.send(frame, heavy)
    }

    pub fn receive(&self) -> Option<Frame> {
        self.lanes.receive()
    }

    /// Acorda quem estiver à espera. O fio da rede despede-se do outro lado e larga o socket.
    pub fn close(&self) {
        self.lanes.close();
        self.start.lock().unwrap().take();
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.close();
    }
}
