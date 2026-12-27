//! O encontro: preparar este lado, trocar ROUTES (faz quem chama) e ligar os dois.
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use quinn::{Endpoint, EndpointConfig, TokioRuntime};
use tokio::time::{Instant, sleep, timeout};

use crate::path::candidates::{Candidates, gather};
use crate::path::gate::Gate;
use crate::path::knock::Key;
use crate::path::routes::Routes;
use crate::path::socket::{Prepare, Sockets};
use crate::quic::bond::Bond;
use crate::quic::keys::{DIRECT, Own};
use crate::quic::stream::Stream;
use crate::quic::transport::{client, server};

/// Do primeiro toque na porta à ligação feita.
const PATIENCE: Duration = Duration::from_secs(8);
/// Um caminho que respondeu mas não deixa ligar cede a vez a outro.
const EACH: Duration = Duration::from_secs(3);
const KNOCKS: Duration = Duration::from_millis(100);
/// Ao fim disto insiste-se mais devagar.
const EAGER: Duration = Duration::from_secs(2);
/// Primeiro byte do fluxo: quem atende só o vê quando chega alguma coisa.
const OPENING: u8 = 1;
/// Até se medir.
const RTT: Duration = Duration::from_millis(100);

/// Porque não se conseguiu, para o painel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    /// O servidor STUN não respondeu: esta rede não deixa passar UDP.
    NoUdp,
    /// Há internet por UDP dos dois lados, mas os routers não se deixam atravessar.
    Nat,
    /// O outro lado apareceu, mas não era quem devia ou não aceitou.
    Refused,
    NoStun,
    Timeout,
}

pub struct Meeting {
    sockets: Sockets,
    own: Own,
    found: Candidates,
    asked: bool,
    flows: bool,
}

pub struct Direct {
    pub stream: Stream,
    pub bond: Bond,
    /// Os dois sabem separar gestos, som e imagem.
    pub flows: bool,
}

impl Meeting {
    /// Abre os sockets e descobre os endereços; demora até 2,5 s. `local`: os endereços das placas.
    pub async fn prepare(stun: &str, local: &[IpAddr], flows: bool, prepare: Prepare<'_>) -> Result<Meeting> {
        let (sockets, own) = (Sockets::open(prepare)?, Own::new()?);
        let found = gather(&sockets, stun, local).await;
        ensure!(!found.addresses.is_empty(), "sem endereços por onde ser alcançado");
        Ok(Meeting { sockets, own, found, asked: !stun.is_empty(), flows })
    }

    pub fn routes(&self, round: u32) -> Routes {
        Routes { round, addresses: self.found.addresses.clone(), certificate: self.own.fingerprint(), flows: self.flows }
    }

    /// Encontra o outro lado. `dial`: este é que liga (quem emitiu o emparelhamento).
    pub async fn join(self, theirs: &Routes, dial: bool) -> Result<Direct, Reason> {
        let (blocked, flows) = (
            if !self.asked {
                Reason::NoStun
            } else if self.found.seen {
                Reason::Nat
            } else {
                Reason::NoUdp
            },
            self.flows && theirs.flows,
        );
        let key = Key::new(self.own.fingerprint(), theirs.certificate).map_err(|_| Reason::Timeout)?;
        let gate = Gate::new(self.sockets, key, theirs.addresses.clone());
        let mut refused = false;
        let meet = async {
            tokio::select! {
                met = connect(&gate, self.own, theirs, dial, &mut refused) => met,
                _ = knock(&gate) => unreachable!("bate-se sempre à porta"),
            }
        };
        match timeout(PATIENCE, meet).await {
            Ok(Ok((stream, bond))) => Ok(Direct { stream, bond, flows }),
            _ if refused => Err(Reason::Refused),
            _ if gate.heard() => Err(Reason::Timeout),
            _ => Err(blocked),
        }
    }
}

async fn knock(gate: &Gate) {
    let start = Instant::now();
    loop {
        gate.knock();
        sleep(if start.elapsed() < EAGER { KNOCKS } else { KNOCKS * 3 }).await;
    }
}

async fn connect(gate: &Arc<Gate>, own: Own, theirs: &Routes, dial: bool, refused: &mut bool) -> Result<(Stream, Bond)> {
    let (own, theirs) = (Arc::new(own), theirs.certificate);
    let config = if dial { None } else { Some(server(&own, theirs, DIRECT, RTT)?) };
    let endpoint = Endpoint::new_with_abstract_socket(EndpointConfig::default(), config, gate.clone(), Arc::new(TokioRuntime))?;
    let mut tried = 0;
    let connection = loop {
        let attempt = if dial {
            // O primeiro que respondeu é o mais rápido.
            let remote = gate.found(tried).await;
            endpoint.connect_with(client(&own, theirs, DIRECT, RTT)?, remote, "bindnet")?
        } else {
            endpoint.accept().await.context("socket fechado")?.accept()?
        };
        tried += 1;
        match timeout(EACH, attempt).await {
            Ok(Ok(connection)) => break connection,
            Ok(Err(_)) => *refused = true,
            Err(_) => {}
        }
    };
    let remote = connection.remote_address();
    gate.close_to(remote);
    let (send, receive) = if dial {
        let (mut send, receive) = connection.open_bi().await?;
        send.write_all(&[OPENING]).await?;
        (send, receive)
    } else {
        let (send, mut receive) = connection.accept_bi().await?;
        let mut opening = [0];
        receive.read_exact(&mut opening).await?;
        ensure!(opening[0] == OPENING, "abertura desconhecida");
        (send, receive)
    };
    let bond = Bond { endpoint, own, theirs, remote, dial, rtt: connection.rtt() };
    Ok((Stream::new(connection, send, receive), bond))
}

#[cfg(test)]
mod tests;
