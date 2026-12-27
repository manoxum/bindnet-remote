use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use bindnet_p2p::quic::bond::Bond;
use bindnet_p2p::quic::keys::{Fingerprint, GESTURES, Own};
use bindnet_p2p::quic::transport::server;
use quinn::{AsyncUdpSocket, Connection, Endpoint, EndpointConfig, TokioRuntime, VarInt};

/// Duas ligações no mesmo par de portas: a imagem pode encher a sua sem tirar a vez aos gestos.
pub struct Session {
    /// O socket, se é só desta sessão.
    alone: Option<Endpoint>,
    /// Gestos e som, em pacotes soltos.
    pub gestures: Connection,
    pub pictures: Connection,
}

impl Drop for Session {
    fn drop(&mut self) {
        let done = VarInt::from_u32(0);
        self.gestures.close(done, b"");
        self.pictures.close(done, b"");
        if let Some(endpoint) = &self.alone {
            endpoint.close(done, b"");
        }
    }
}

/// Encontra o outro lado neste socket. `rtt`: o que o canal TCP mediu.
pub async fn meet(socket: Arc<dyn AsyncUdpSocket>, remote: SocketAddr, own: Own, theirs: Fingerprint, dial: bool, rtt: Duration) -> Result<Session> {
    let first = if dial { None } else { Some(server(&own, theirs, GESTURES, rtt)?) };
    let endpoint = Endpoint::new_with_abstract_socket(EndpointConfig::default(), first, socket, Arc::new(TokioRuntime))?;
    let bond = Bond { endpoint: endpoint.clone(), own: Arc::new(own), theirs, remote, dial, rtt };
    let mut session = beside(&bond).await?;
    session.alone = Some(endpoint);
    Ok(session)
}

/// As duas ligações ao lado de outra que já junta os dois.
pub async fn beside(bond: &Bond) -> Result<Session> {
    let (gestures, pictures) = bond.pair().await?;
    Ok(Session { alone: None, gestures, pictures })
}
