//! O que o agente conta ao programa Bindnet.
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

use super::CardStatus;
use crate::devices::support::Support;
use crate::phone::Device;
use crate::sound::Output;
use crate::wire::messages::Monitor;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tell<'a> {
    Status(&'a Status),
    /// `offline`: falta de ligação; o ficheiro pode seguir por outro caminho.
    Transfer {
        id: &'a str,
        sent: u64,
        done: bool,
        error: String,
        offline: bool,
    },
    Received {
        node: &'a str,
        name: &'a str,
        path: PathBuf,
        size: u64,
    },
    /// O que se largou na borda chegou ou falhou; `sent`: saiu daqui (senão, chegou cá).
    Dropped {
        node: &'a str,
        sent: bool,
        error: String,
        /// Só quando chegou cá: a pasta onde ficou.
        path: String,
        /// Para o histórico: o primeiro nome, quantos foram largados e os bytes; nunca o conteúdo.
        name: String,
        items: usize,
        size: u64,
    },
    /// O outro computador recusou os ficheiros copiados aqui.
    Refused {
        node: &'a str,
    },
    /// Um nó trancado enviou a prova do PIN ou da senha; `medium` diz se veio de perto.
    Unlock {
        node: &'a str,
        entry: &'a str,
        proof: &'a str,
        medium: &'a str,
    },
}

#[derive(Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub host: String,
    pub os: &'static str,
    pub width: u32,
    pub height: u32,
    pub problem: String,
    /// O sistema parou a partilha: o pedido `retry` volta a abri-la.
    pub stopped: bool,
    pub adb_devices: Vec<Device>,
    /// Monitores deste computador.
    pub screens: Vec<Monitor>,
    /// Monitores daqui a mostrar o ecrã de um nó: nome do monitor → nó. A grelha usa isto para
    /// pôr o nó na célula do monitor, em vez do ladrilho «Este».
    pub projected: BTreeMap<String, String>,
    pub nodes: BTreeMap<String, NodeStatus>,
    /// Canais abertos para os serviços, por nó: não dependem de haver acordo de controle.
    pub services: BTreeMap<String, Vec<LinkStatus>>,
    /// Redes que passam por um cabo USB: o painel não as distingue das outras.
    pub cables: Vec<Cable>,
    /// Endereços deste computador nas redes dos contentores: o painel vê com eles o que lhe entrego.
    pub bridges: Vec<String>,
    /// Saídas de som deste computador.
    pub outputs: Vec<Output>,
    /// O som deste computador sai pela placa «Bindnet».
    pub sound_on: bool,
    /// A câmara e o micro de cada celular, por nó e aparelho.
    pub cards: BTreeMap<String, BTreeMap<String, CardStatus>>,
    /// Como aparecem neste computador e o que falta; nulo até se saber.
    pub card_support: Option<Support>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Cable {
    pub net: String,
    pub kind: &'static str,
}

#[derive(Default, PartialEq, Serialize)]
pub struct NodeStatus {
    pub connected: bool,
    /// Há o que repor com ele, à espera do PIN ou da senha dele.
    #[serde(rename = "awaitingPin")]
    pub awaiting_pin: bool,
    /// Trancado: tem de voltar a mostrar o PIN ou a senha daqui.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gated: bool,
    pub controlling: bool,
    pub controlled: bool,
    /// Um dos dois está a ser monitor do outro neste momento.
    pub projecting: bool,
    /// O ecrã daqui está projetado num monitor dele: a bandeja pode parar só a projeção.
    #[serde(rename = "projectedThere", skip_serializing_if = "std::ops::Not::not")]
    pub projected_there: bool,
    /// Este computador está a usá-lo como monitor extra: o botão passa a «Parar».
    pub extended: bool,
    /// O monitor extra nesse nó aceita «Maximizar», «Ecrã inteiro» e «Restaurar».
    pub window_state: bool,
    pub width: u32,
    pub height: u32,
    pub problem: String,
    pub links: Vec<LinkStatus>,
    pub screens: Vec<Monitor>,
    /// Num Windows: a chave com que este nó assina para aqui, e a sua impressão, para autorizar o UAC
    /// e o ecrã bloqueado. No controlador: a impressão da chave que usa para esse nó.
    #[serde(rename = "uacKey", skip_serializing_if = "String::is_empty")]
    pub uac_key: String,
    #[serde(rename = "uacPrint", skip_serializing_if = "String::is_empty")]
    pub uac_print: String,
    #[serde(rename = "uacOwnPrint", skip_serializing_if = "String::is_empty")]
    pub uac_own_print: String,
    /// Ver e responder aos UAC na projeção: daqui para ele, e dele para aqui. Só quando os dois o sabem fazer.
    #[serde(rename = "uacWatches", skip_serializing_if = "Option::is_none")]
    pub uac_watches: Option<crate::hub::uac::Watches>,
    #[serde(rename = "uacAdmits", skip_serializing_if = "Option::is_none")]
    pub uac_admits: Option<crate::hub::uac::Admits>,
    /// Pode tocar o som deste computador, e se o está a tocar.
    pub speaker: bool,
    pub speaking: bool,
    /// Chega agora som dele a este computador: o que não tem pressa dá-lhe a vez.
    pub hearing: bool,
    /// Está a ver o ecrã deste computador.
    pub viewing: bool,
    /// Tem o rato ou o teclado deste computador agora.
    pub acting: bool,
    /// A cor do cursor dele.
    pub color: &'static str,
    /// O que está em uso agora, para o histórico do painel; nunca o conteúdo.
    pub sessions: Vec<SessionUse>,
    /// Como está a internet direta; nada enquanto não se tentou.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p2p: Option<DirectStatus>,
    /// A depuração do celular, se ele a deixa pedir.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<crate::hub::DebugStatus>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DirectStatus {
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// Uma sessão em uso, vista deste computador.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SessionUse {
    /// `control` ou `display` (monitor extra).
    pub kind: &'static str,
    /// `out`: controlo ou vejo o outro, ou ele é monitor meu; `in`: o contrário.
    pub direction: &'static str,
    pub uses: Vec<&'static str>,
    pub medium: &'static str,
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkStatus {
    pub name: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    /// Das últimas medidas, no máximo 32: metade demorou até p50 e quase todas até p95.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_p50_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_p95_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_samples: Option<usize>,
    /// O caminho passa pelo hotspot de um dos dois nós; numa outra rede não se diz nada.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hotspot: bool,
    #[serde(rename = "use")]
    pub usage: &'static str,
    /// O que passa agora em cada sentido e o máximo já visto, em kbit/s.
    pub sent_kbps: u64,
    pub received_kbps: u64,
    pub best_kbps: u64,
    /// Tipos de conteúdo que passaram nos últimos segundos; vazio = em espera.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carries: Option<Vec<&'static str>>,
}

pub fn tell(message: &Tell) {
    use std::io::Write;
    if let Ok(line) = serde_json::to_string(message) {
        let _ = writeln!(std::io::stdout().lock(), "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um painel antigo lê o mesmo de sempre; o que é novo só aparece quando se sabe.
    #[test]
    fn what_is_new_is_optional() {
        let old = LinkStatus { name: "Wi-Fi".into(), kind: "network", usage: "idle", ..LinkStatus::default() };
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"name":"Wi-Fi","kind":"network","use":"idle","sentKbps":0,"receivedKbps":0,"bestKbps":0}"#);
        let new = LinkStatus { latency_p50_ms: Some(0.95), latency_p95_ms: Some(2.64), latency_samples: Some(32), hotspot: true, ..old };
        assert!(serde_json::to_string(&new).unwrap().contains(r#""latencyP50Ms":0.95,"latencyP95Ms":2.64,"latencySamples":32,"hotspot":true"#));
    }
}
