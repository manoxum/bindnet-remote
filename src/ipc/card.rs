//! A câmara e o micro de um celular neste computador.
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
    /// Cresce a cada «Parar» deste computador.
    pub stop: i64,
    /// O que se pediu à câmara, tal como segue para o celular; `turn` cresce a cada pedido.
    pub wish: Value,
}

impl CardNode {
    pub fn secret(&self, issuer: bool) -> Option<Secret> {
        Some(Secret { id: hex(&self.id)?, key: hex(&self.key)?, issuer })
    }

    pub fn turn(&self) -> i64 {
        self.wish["turn"].as_i64().unwrap_or(0)
    }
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
