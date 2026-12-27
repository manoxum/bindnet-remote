//! Bater à porta e ligar: um lado liga pelo caminho mais rápido, o outro atende.
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use quinn::{Endpoint, EndpointConfig, TokioRuntime};
use tokio::time::{Instant, sleep, timeout};

use crate::path::gate::Gate;
use crate::path::routes::Routes;
use crate::quic::bond::Bond;
use crate::quic::keys::{DIRECT, Own};
use crate::quic::stream::Stream;
use crate::quic::transport::{client, server};

/// Um caminho que respondeu mas não deixa ligar cede a vez a outro.
const EACH: Duration = Duration::from_secs(3);
/// As primeiras batidas seguidas: a que chega antes de o outro abrir a porta perde-se.
const FIRST: Duration = Duration::from_millis(20);
const HURRY: Duration = Duration::from_millis(200);
const KNOCKS: Duration = Duration::from_millis(100);
/// Ao fim disto insiste-se mais devagar.
const EAGER: Duration = Duration::from_secs(2);
/// Primeiro byte do fluxo: quem atende só o vê quando chega alguma coisa.
const OPENING: u8 = 1;
/// Até se medir.
const RTT: Duration = Duration::from_millis(100);

pub(super) async fn knock(gate: &Gate) {
    let start = Instant::now();
    loop {
        gate.knock();
        let since = start.elapsed();
        sleep(if since < HURRY {
            FIRST
        } else if since < EAGER {
            KNOCKS
        } else {
            KNOCKS * 3
        })
        .await;
    }
}

pub(super) async fn connect(gate: &Arc<Gate>, own: Own, theirs: &Routes, dial: bool, refused: &mut bool) -> Result<(Stream, Bond)> {
    let (own, theirs) = (Arc::new(own), theirs.certificate);
    let config = if dial { None } else { Some(server(&own, theirs, DIRECT, RTT)?) };
    let endpoint = Endpoint::new_with_abstract_socket(EndpointConfig::default(), config, gate.clone(), Arc::new(TokioRuntime))?;
    let mut tried = vec![];
    let connection = loop {
        let attempt = if dial {
            let remote = gate.found(&tried).await;
            tried.push(remote);
            endpoint.connect_with(client(&own, theirs, DIRECT, RTT)?, remote, "bindnet")?
        } else {
            endpoint.accept().await.context("socket fechado")?.accept()?
        };
        match timeout(EACH, attempt).await {
            Ok(Ok(connection)) => break connection,
            Ok(Err(_)) => *refused = true,
            Err(_) => {}
        }
    };
    let remote = connection.remote_address();
    gate.settle(remote);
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
