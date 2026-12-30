use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use tokio::net::TcpStream;

use super::listener::{Entry, carries_udp, tune_for};
use super::rest::rest;
use super::{Connected, claim, interfaces, path};
use crate::link::Set;
use crate::wire::conn::{self, NETWORK, Refused, Secret, USB};
use crate::wire::pacts::{OLD, Pact};
use routes::{Through, open, routes};

mod routes;

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const MAX_PAUSE: Duration = Duration::from_secs(10);

/// Onde procurar um nó: os endereços do emparelhamento e os que ele próprio anuncia.
#[derive(Default)]
pub struct Places {
    pub hosts: Vec<String>,
    pub bluetooth: String,
}

/// Mantém um canal por cada caminho possível até ao nó. Acaba quando a tarefa é largada.
pub async fn keep(secret: Secret, places: Arc<Mutex<Places>>, links: Arc<Set>, connected: impl Fn(Connected) + Clone + Send + 'static) {
    let mut pause = FIRST_PAUSE;
    // À parte: ligar por Bluetooth demora segundos e não pode atrasar a volta à rede.
    let mut radio = tokio::task::JoinSet::new();
    loop {
        let before = links.links().len();
        let (hosts, bluetooth) = {
            let places = places.lock().unwrap();
            (places.hosts.clone(), places.bluetooth.clone())
        };
        let mut attempts = tokio::task::JoinSet::new();
        let media = links.agreed().either();
        for (address, through) in routes(&hosts) {
            let kind = through.as_ref().map_or("network", |(name, _)| interfaces::medium_of(name).kind);
            if !media.has(kind) {
                continue;
            }
            let known = through.as_ref().map(|(_, local)| path(&local.to_string(), &address.ip().to_string()));
            let used = links
                .links()
                .iter()
                .filter(|link| !link.udp && !link.outgrown() && !(link.worn() && !links.busy()))
                .any(|link| known.as_ref().map_or(link.remote == address.ip().to_string(), |known| link.path == *known));
            if !used {
                let (secret, connected) = (secret.clone(), connected.clone());
                attempts.spawn(async move {
                    if let Ok(link) = dial(address, through, &secret).await {
                        connected(link);
                    }
                });
            }
        }
        while radio.try_join_next().is_some() {}
        if radio.is_empty() && media.has("bluetooth") && !bluetooth.is_empty() && !links.links().iter().any(|link| link.medium.kind == "bluetooth") {
            let (secret, connected) = (secret.clone(), connected.clone());
            radio.spawn(async move {
                if let Ok(link) = dial_bluetooth(bluetooth, &secret).await {
                    connected(link);
                }
            });
        }
        attempts.join_all().await;
        pause = if links.links().is_empty() || links.links().len() > before { FIRST_PAUSE } else { (pause * 2).min(MAX_PAUSE) };
        // Mudou a rede ou caiu um canal: marca-se já pelos caminhos novos, outra vez com recuo curto.
        if rest(pause, &links, interfaces::addresses).await {
            pause = FIRST_PAUSE;
        }
    }
}

/// Por cabo declara-se «USB»; se o outro lado não o vir assim, vale como rede para os dois.
async fn dial(address: SocketAddr, through: Through, secret: &Secret) -> Result<Connected> {
    let first = shake(open(address, &through).await?, address, secret, false).await;
    match first {
        Err((true, problem)) if problem.is::<Refused>() => shake(open(address, &through).await?, address, secret, true).await,
        first => first,
    }
    .map_err(|(_, problem)| problem)
}

/// Em caso de erro diz também se se declarou cabo.
async fn shake(stream: TcpStream, address: SocketAddr, secret: &Secret, plain: bool) -> Result<Connected, (bool, anyhow::Error)> {
    let ends = (stream.local_addr().map_err(|problem| (false, anyhow::Error::from(problem)))?, address);
    let (local, remote) = (ends.0.ip(), address.ip());
    let mut medium = interfaces::medium_between(&interfaces::read().await, &local, &remote);
    let old = Pact::of(secret).version() == OLD;
    if plain && medium.kind == "usb" {
        medium.kind = "network";
    }
    // Um nó antigo só conhece «rede», mesmo por cabo.
    let declared = if old { NETWORK } else { claim::code(medium.kind) };
    let way = path(&local.to_string(), &remote.to_string());
    tune_for(&stream, medium.kind, medium.kind == "network" && interfaces::hotspot(&way, &remote.to_string()));
    let ends = carries_udp(&medium, Entry::Network).then_some(ends);
    let (reader, writer) = conn::dial(Box::new(stream), declared, secret).await.map_err(|problem| (declared == USB, problem))?;
    let remote = remote.to_string();
    Ok(Connected { node: secret.id, reader, writer, medium, path: way, remote, dialed: true, ends, flows: None })
}

#[cfg(target_os = "linux")]
async fn dial_bluetooth(address: String, secret: &Secret) -> Result<Connected> {
    let stream = super::bluetooth::dial(&address).await?;
    let (reader, writer) = conn::dial(Box::new(stream), conn::BLUETOOTH, secret).await?;
    Ok(Connected {
        node: secret.id,
        reader,
        writer,
        medium: super::bluetooth::medium(),
        path: "bluetooth".into(),
        remote: address,
        dialed: true,
        ends: None,
        flows: None,
    })
}

#[cfg(not(target_os = "linux"))]
async fn dial_bluetooth(_: String, _: &Secret) -> Result<Connected> {
    anyhow::bail!("Bluetooth indisponível neste sistema")
}
