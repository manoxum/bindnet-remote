//! Uma tentativa: preparar este lado, trocar ROUTES, encontrar o outro e provar o acordo.
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use bindnet_p2p::meeting::{Direct, Meeting, Reason};
use bindnet_p2p::path::routes::Routes;
use tokio::sync::watch;
use tokio::time::timeout;

use super::rendezvous::Site;
use crate::link::Medium;
use crate::net::{Connected, interfaces};
use crate::wire::conn::{self, DIRECT};
use crate::wire::frames::ROUTES;
use bindnet_p2p::near::session::beside;

pub const MEDIUM: &str = "p2p";
/// Quanto se espera pelo ROUTES do outro: ele também tem de descobrir os endereços dele.
const REPLY: Duration = Duration::from_secs(10);

pub type Offers = watch::Receiver<Option<Arc<Routes>>>;

/// `offer`: o que o outro enviou, se foi ele que começou.
pub async fn attempt(site: &Site, round: u32, offer: Option<Arc<Routes>>, mut offers: Offers) -> Result<Connected, &'static str> {
    let stun = site.stun.lock().unwrap().clone();
    let local: Vec<_> = interfaces::physical().iter().map(|interface| interface.ip()).collect();
    let meeting = Meeting::prepare(&stun, &local, site.flows, &|_| true).await.map_err(|_| "no_udp")?;
    site.gateway.send(ROUTES, meeting.routes(round).encode());
    let theirs = match offer {
        Some(offer) => offer,
        None => {
            let reply = timeout(REPLY, offers.wait_for(|offer| offer.as_ref().is_some_and(|offer| offer.round == round))).await;
            reply.ok().and_then(Result::ok).and_then(|offer| offer.clone()).ok_or("timeout")?
        }
    };
    let direct = meeting.join(&theirs, site.secret.issuer).await.map_err(name)?;
    prove(site, direct).await.map_err(|_| "refused")
}

/// Por dentro, o mesmo aperto de mão de qualquer canal: só ele prova o acordo.
async fn prove(site: &Site, direct: Direct) -> Result<Connected> {
    let Direct { stream, bond, flows } = direct;
    let (secret, raw) = (&site.secret, Box::new(stream));
    let (reader, writer) = if secret.issuer {
        conn::dial(raw, DIRECT, secret).await?
    } else {
        let (reader, writer, ..) = conn::accept(raw, |id| (*id == secret.id).then(|| secret.clone())).await?;
        (reader, writer)
    };
    // Sem as ligações separadas a sessão vai toda por esta.
    let flows = if flows { beside(&bond).await.ok() } else { None };
    let medium = Medium { kind: MEDIUM, name: "Internet direta".into() };
    let place = || MEDIUM.to_string();
    Ok(Connected { node: secret.id, reader, writer, medium, path: place(), remote: place(), dialed: secret.issuer, ends: None, flows })
}

/// O motivo, com o nome que o painel conhece.
fn name(reason: Reason) -> &'static str {
    match reason {
        Reason::NoUdp => "no_udp",
        Reason::Nat => "nat",
        Reason::Refused => "refused",
        Reason::NoStun => "no_stun",
        Reason::Timeout => "timeout",
    }
}
