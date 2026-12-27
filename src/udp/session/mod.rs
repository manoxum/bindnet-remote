use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use quinn::congestion::ControllerFactory;
use quinn::{
    AckFrequencyConfig, AsyncUdpSocket, ClientConfig, Connection, Endpoint, EndpointConfig, IdleTimeout, ServerConfig, TokioRuntime, TransportConfig, VarInt,
};
use tokio::time::timeout;

use super::keys::{GESTURES, Own, PICTURES};
use rhythm::{Measured, Steady};

mod rhythm;

const PATIENCE: Duration = Duration::from_secs(5);
/// Imagens (ou ficheiros) a chegar ao mesmo tempo, e quanto se guarda de cada.
const STREAMS: u32 = 4;
const STREAM_WINDOW: u32 = 4 << 20;
/// Quanto se pode guardar uma confirmação: quanto mais cedo chega, mais cedo se repete o perdido.
const CONFIRM: Duration = Duration::from_millis(5);

/// Duas ligações no mesmo par de portas: a imagem pode encher a sua sem tirar a vez aos gestos.
pub struct Session {
    endpoint: Endpoint,
    /// Gestos e som, em pacotes soltos.
    pub gestures: Connection,
    pub pictures: Connection,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.endpoint.close(VarInt::from_u32(0), b"");
    }
}

fn transport(rtt: Duration, name: &[u8]) -> Arc<TransportConfig> {
    let (mut config, mut confirming) = (TransportConfig::default(), AckFrequencyConfig::default());
    confirming.max_ack_delay(Some(CONFIRM));
    let rhythm: Arc<dyn ControllerFactory + Send + Sync> = if name == PICTURES { Arc::new(Measured) } else { Arc::new(Steady) };
    config
        .initial_rtt(rtt.clamp(Duration::from_millis(10), Duration::from_millis(333)))
        .max_idle_timeout(Some(IdleTimeout::from(VarInt::from_u32(PATIENCE.as_millis() as u32))))
        .ack_frequency_config(Some(confirming))
        .congestion_controller_factory(rhythm)
        .max_concurrent_bidi_streams(0u32.into())
        .max_concurrent_uni_streams(STREAMS.into())
        .stream_receive_window(STREAM_WINDOW.into())
        .receive_window((2 * STREAM_WINDOW).into())
        .datagram_receive_buffer_size(Some(64 << 10))
        // Um pacote por sair já está ultrapassado pelo seguinte, que leva o mesmo e mais.
        .datagram_send_buffer_size(4 << 10);
    Arc::new(config)
}

/// Encontra o outro lado neste socket. `rtt`: o que o canal TCP mediu.
pub async fn meet(socket: Arc<dyn AsyncUdpSocket>, remote: SocketAddr, own: &Own, theirs: Vec<u8>, dial: bool, rtt: Duration) -> Result<Session> {
    // Uma de cada vez: quem atende sabe assim qual é, e o nome confirma-o no aperto de mão.
    let server = |name| -> Result<Arc<ServerConfig>> {
        let mut config = ServerConfig::with_crypto(Arc::new(own.server(theirs.clone(), name)?));
        config.migration(false).max_incoming(1).transport_config(transport(rtt, name));
        Ok(Arc::new(config))
    };
    let first = if dial { None } else { Some(ServerConfig::clone(&*server(GESTURES)?)) };
    let endpoint = Endpoint::new_with_abstract_socket(EndpointConfig::default(), first, socket, Arc::new(TokioRuntime))?;
    let open = async |name| {
        if dial {
            let mut config = ClientConfig::new(Arc::new(own.client(theirs.clone(), name)?));
            config.transport_config(transport(rtt, name));
            return anyhow::Ok(endpoint.connect_with(config, remote, "bindnet")?.await?);
        }
        loop {
            let incoming = endpoint.accept().await.context("socket fechado")?;
            if incoming.remote_address() == remote {
                return Ok(incoming.accept_with(server(name)?)?.await?);
            }
            incoming.ignore();
        }
    };
    let both = async { anyhow::Ok((open(GESTURES).await?, open(PICTURES).await?)) };
    let (gestures, pictures) = timeout(PATIENCE, both).await.context("sem resposta por UDP")??;
    // Não entra mais ninguém por este socket.
    endpoint.set_server_config(None);
    Ok(Session { endpoint, gestures, pictures })
}
