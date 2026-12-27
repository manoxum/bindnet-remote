use serde::Deserialize;

use super::{CardNode, hex};
use crate::wire::conn::Secret;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TunnelNode {
    pub id: String,
    pub key: String,
    pub issuer: bool,
    pub name: String,
    /// O nó a que pertence, em `nodes` se tiver acordo de controle ou de ecrã.
    pub node: String,
    /// A câmara e o micro dele que se podem usar aqui agora.
    pub cards: Vec<CardNode>,
    /// Meios por onde se aceita quem usa os serviços; vazio = todos.
    pub media: Vec<String>,
    /// Só num computador: com que o painel prova que é ele a pedir uma ligação aos serviços do outro.
    pub entrance: String,
    /// Só num celular: com que o painel prova que é ele a perguntar por que meio chegam os pedidos.
    pub asks: String,
}

impl TunnelNode {
    /// `None` num celular, ou de um painel que ainda não sabe pedir ligações.
    pub fn entrance(&self) -> Option<[u8; 32]> {
        hex(&self.entrance)
    }

    pub fn asks(&self) -> Option<[u8; 32]> {
        hex(&self.asks)
    }

    pub fn secret(&self) -> Option<Secret> {
        Some(Secret { id: hex(&self.id)?, key: hex(&self.key)?, issuer: self.issuer })
    }

    /// A chave dos serviços e as dos aparelhos do mesmo celular.
    pub fn secrets(&self) -> impl Iterator<Item = Secret> {
        self.secret().into_iter().chain(self.cards.iter().filter_map(|card| card.secret(self.issuer)))
    }
}
