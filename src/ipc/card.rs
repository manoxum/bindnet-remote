//! A câmara e o micro de um celular neste computador.
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{LinkStatus, hex};
use crate::wire::cards::DeviceInfo;
use crate::wire::conn::Secret;

/// Um aparelho que se pode usar aqui enquanto a autorização dada no celular valer.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CardNode {
    /// `camera` ou `microphone`.
    pub device: String,
    pub id: String,
    pub key: String,
    pub media: Vec<String>,
    /// Segundos desde 1970; 0 = sem prazo. Vale mesmo que o Bindnet deixe de responder.
    #[serde(rename = "expiresAt")]
    pub expires_at: u64,
    /// Cresce a cada «Parar» deste computador.
    pub stop: i64,
    /// O que se pediu à câmara, tal como segue para o celular; `turn` cresce a cada pedido.
    pub wish: Value,
}

impl CardNode {
    /// A chave da ligação, enquanto o prazo durar.
    pub fn secret(&self, issuer: bool) -> Option<Secret> {
        if expired(self.expires_at) {
            return None;
        }
        Some(Secret { id: hex(&self.id)?, key: hex(&self.key)?, issuer })
    }

    pub fn turn(&self) -> i64 {
        self.wish["turn"].as_i64().unwrap_or(0)
    }
}

/// Já passou o prazo `at`, em segundos desde 1970 (0 = nunca)?
pub fn expired(at: u64) -> bool {
    at != 0 && UNIX_EPOCH.elapsed().is_ok_and(|now| now.as_secs() >= at)
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct CardStatus {
    /// `on` enquanto está a chegar; senão `off`.
    pub state: &'static str,
    /// Por onde os programas o veem.
    pub method: &'static str,
    /// Porque parou ou não começou.
    pub problem: String,
    #[serde(flatten)]
    pub info: DeviceInfo,
    pub links: Vec<LinkStatus>,
}
