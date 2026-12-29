//! O lado do telefone na internet direta entre Bindnets (`bindnet-meet/1`, ver o pacote
//! `pairing/meet` do backend): bate à porta do computador, liga-se por QUIC, diz quem é e abre uma
//! porta local por onde cada ligação TCP vai num fio próprio. Quem está do outro lado prova-se por
//! dentro, pelo TLS com a CA do computador ou pelo código e o QR ao emparelhar.
mod door;
pub mod knock;
mod tls;
#[cfg(test)]
mod tests;

use std::net::{IpAddr, SocketAddr, UdpSocket as StdSocket};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use crate::path::socket::{Prepare, mark};

/// Quanto se insiste: dá tempo a colar no computador o endereço deste telefone.
const PATIENCE: Duration = Duration::from_secs(180);
const EACH_TRY: Duration = Duration::from_secs(3);
const STUN_PATIENCE: Duration = Duration::from_millis(2500);

pub struct Target {
    /// O endereço P2P do computador.
    pub address: SocketAddr,
    /// Servidor STUN, para saber com que endereço este telefone é visto; vazio = não se pergunta.
    pub stun: String,
    /// A chave das batidas, já emparelhado; vazia antes disso.
    pub key: Vec<u8>,
    /// A apresentação, em JSON.
    pub hello: String,
    /// A porta UDP da última vez (o computador ainda a conhece); 0 = qualquer.
    pub port: u16,
}

/// A porta local e o segredo com que cada ligação a ela tem de começar.
#[derive(Clone, Debug)]
pub struct Door {
    pub port: u16,
    pub token: [u8; 16],
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// O endereço deste telefone visto de fora.
    pub own: Option<SocketAddr>,
    /// A porta UDP em uso.
    pub local: u16,
    pub door: Option<Door>,
    /// Acabou, e porquê.
    pub ended: Option<String>,
}

pub type Protect = Box<dyn Fn(&Socket) -> bool + Send + Sync>;

/// Corre até a ligação acabar. `prepare` tira cada socket da VPN do app.
pub async fn run(target: Target, prepare: Protect, state: Arc<watch::Sender<State>>) {
    let problem = match live(&target, &*prepare, &state).await {
        Ok(()) => "a ligação ao computador acabou".to_string(),
        Err(problem) => problem.to_string(),
    };
    state.send_modify(|now| (now.door, now.ended) = (None, Some(problem)));
}

async fn live(target: &Target, prepare: Prepare<'_>, state: &watch::Sender<State>) -> Result<()> {
    let socket = open(target.address.ip(), target.port, prepare)?;
    let local = socket.local_addr()?.port();
    state.send_modify(|now| now.local = local);
    let socket = UdpSocket::from_std(socket)?;
    let own = match target.stun.as_str() {
        "" => None,
        stun => crate::path::candidates::seen_by(&socket, stun, STUN_PATIENCE).await,
    };
    state.send_modify(|now| now.own = own);
    let socket = socket.into_std()?;
    // As batidas saem pelo mesmo socket do QUIC: é essa porta que o NAT tem de abrir.
    let knocks = socket.try_clone()?;
    let endpoint = quinn::Endpoint::new(quinn::EndpointConfig::default(), None, socket, Arc::new(quinn::TokioRuntime))?;
    let config = tls::client()?;
    let end = Instant::now() + PATIENCE;
    let connection = loop {
        knock(&knocks, target).await?;
        let attempt = endpoint.connect_with(config.clone(), target.address, "bindnet")?;
        match timeout(EACH_TRY, attempt).await {
            Ok(Ok(connection)) => break connection,
            _ if Instant::now() >= end => bail!("o computador não respondeu neste endereço"),
            // Recusado logo (ainda não atende): não repetir sem parar.
            _ => sleep(Duration::from_millis(500)).await,
        }
    };
    door::serve(connection, &target.hello, state).await
}

async fn knock(socket: &StdSocket, target: &Target) -> Result<()> {
    for _ in 0..3 {
        let _ = socket.send_to(&knock::packet(&target.key)?, target.address);
        sleep(Duration::from_millis(60)).await;
    }
    Ok(())
}

fn open(towards: IpAddr, port: u16, prepare: Prepare) -> Result<StdSocket> {
    let v4 = towards.is_ipv4();
    let any: IpAddr = if v4 { std::net::Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv6Addr::UNSPECIFIED.into() };
    let socket = Socket::new(Domain::for_address(SocketAddr::new(any, 0)), Type::DGRAM, Some(Protocol::UDP))?;
    mark(&socket, v4);
    if !prepare(&socket) {
        bail!("socket recusado");
    }
    if socket.bind(&SocketAddr::new(any, port).into()).is_err() {
        socket.bind(&SocketAddr::new(any, 0).into()).context("sem porta UDP")?;
    }
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}
