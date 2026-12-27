//! Dois nós que já se encontraram num par de portas: podem abrir ali mais ligações, cada uma com o
//! seu ritmo, e em todas se confere quem está do outro lado.
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use quinn::{Connection, Endpoint};
use tokio::time::timeout;

use crate::quic::keys::{Fingerprint, GESTURES, Own, PICTURES};
use crate::quic::transport::{client, server};

const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Bond {
    pub endpoint: Endpoint,
    pub own: Arc<Own>,
    pub theirs: Fingerprint,
    pub remote: SocketAddr,
    /// Este lado é que liga.
    pub dial: bool,
    pub rtt: Duration,
}

impl Bond {
    pub async fn open(&self, name: &[u8]) -> Result<Connection> {
        if self.dial {
            return Ok(self.endpoint.connect_with(client(&self.own, self.theirs, name, self.rtt)?, self.remote, "bindnet")?.await?);
        }
        loop {
            let incoming = self.endpoint.accept().await.context("socket fechado")?;
            if incoming.remote_address() == self.remote {
                return Ok(incoming.accept_with(Arc::new(server(&self.own, self.theirs, name, self.rtt)?))?.await?);
            }
            incoming.ignore();
        }
    }

    /// As duas ligações da sessão: a imagem pode encher a sua sem tirar a vez aos gestos. Uma de
    /// cada vez: quem atende sabe assim qual é, e o nome confirma-o no aperto de mão.
    pub async fn pair(&self) -> Result<(Connection, Connection)> {
        let both = async { anyhow::Ok((self.open(GESTURES).await?, self.open(PICTURES).await?)) };
        let found = timeout(PATIENCE, both).await.context("sem resposta por UDP")??;
        // Não entra mais ninguém por este socket.
        self.endpoint.set_server_config(None);
        Ok(found)
    }
}
