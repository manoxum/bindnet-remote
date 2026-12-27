//! O encontro: preparar este lado, trocar ROUTES (faz quem chama) e ligar os dois.
use std::net::IpAddr;
use std::time::Duration;

use anyhow::{Result, ensure};
use tokio::time::timeout;

use crate::path::candidates::{Candidates, gather};
use crate::path::gate::Gate;
use crate::path::knock::Key;
use crate::path::routes::Routes;
use crate::path::socket::{Prepare, Sockets};
use crate::quic::bond::Bond;
use crate::quic::keys::Own;
use crate::quic::stream::Stream;

mod connect;

use connect::{connect, knock};

/// Do primeiro toque na porta à ligação feita.
const PATIENCE: Duration = Duration::from_secs(8);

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

#[cfg(test)]
mod tests;
