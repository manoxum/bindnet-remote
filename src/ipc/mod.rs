//! Conversa com o programa Bindnet, que tem a sessão iniciada: uma linha JSON por mensagem.
//! Quando ele fecha, este processo acaba.
use std::path::PathBuf;

mod card;
mod session;
mod tell;
mod tunnel;

use serde::Deserialize;

pub use card::{CardNode, CardStatus, expired};
pub use session::SessionRule;
pub use tell::{Cable, DirectStatus, LinkStatus, NodeStatus, SessionUse, Status, Tell, tell};
pub use tunnel::TunnelNode;

use crate::link::{Media, Rules};
use crate::wire::conn::Secret;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Config(Config),
    Send {
        id: String,
        node: String,
        path: PathBuf,
        name: String,
    },
    Cancel {
        id: String,
    },
    /// O que o backend respondeu ao PIN ou à senha que um nó enviou.
    Unlocked {
        node: String,
        result: u8,
    },
    /// «Usar como monitor extra», pedido neste computador.
    Extend {
        node: String,
    },
    /// «Parar» no mesmo botão: o nó deixa de ser monitor deste computador.
    Unextend {
        node: String,
    },
    /// «Projetar neste monitor»: um monitor daqui passa a mostrar o ecrã de um nó já controlado,
    /// na sua própria célula da grelha.
    Project {
        node: String,
        monitor: String,
    },
    /// «Parar» no mesmo botão: o monitor volta a ser deste computador.
    Unproject {
        monitor: String,
    },
    /// Estado da janela no nó que serve de monitor: `maximize`, `fullscreen` ou `restore`.
    #[serde(rename_all = "camelCase")]
    WindowState {
        node: String,
        state: String,
    },
    /// «Encerrar todas as ligações»: larga todas as sessões ativas, avisando cada par antes de
    /// fechar; não para o agente nem muda os acordos — um «Projetar»/«Ver ecrã» pode recomeçar.
    EndAll,
    /// «Desfazer espelho de janelas»: ver `hub/unmirror.rs`.
    Unmirror,
    /// Passar a ver e responder, daqui, aos UAC desse Windows: começa a comparar o código.
    UacWatch {
        node: String,
    },
    /// Desistir disso.
    UacForget,
    /// O Windows disse «Ligado»: fixa-se a identidade dele, com a palavra escolhida aqui.
    UacPin {
        node: String,
        word: String,
    },
    /// Neste Windows: deixar esse nó. O UAC abre-o o programa Bindnet.
    UacAdmit {
        node: String,
    },
    /// Neste Windows: retirar a esse nó uma parte do que se autorizou.
    UacTake {
        node: String,
        part: crate::hub::uac::Part,
    },
    /// «Retomar»: volta a abrir o que o sistema parou, retirou ou recusou. Ver `hub/retry.rs`.
    Retry,
    /// Neste Windows: «Retirar o acesso» a todos.
    UacClear,
    /// Na bandeja de quem é mostrado: para só a projeção; o acordo continua.
    StopProjected {
        node: String,
    },
}

#[derive(Clone, Deserialize)]
pub struct Config {
    /// Nome deste computador para os outros.
    pub name: String,
    /// Pasta privada: permissões guardadas e ficheiros recebidos.
    pub dir: PathBuf,
    pub nodes: Vec<Node>,
    /// Servidor STUN; vazio = desligado.
    #[serde(default)]
    pub stun: String,
    /// Célula de cada monitor deste computador.
    #[serde(default)]
    pub screens: Cells,
    /// Nós que trocam serviços com este computador pelos nossos canais: celulares, e computadores
    /// pela internet direta.
    #[serde(default)]
    pub tunnels: Vec<TunnelNode>,
    /// Para onde vai o som deste computador.
    #[serde(default)]
    pub sound: SoundGroup,
    /// Quantas pessoas podem ver e controlar este computador ao mesmo tempo; 0 = sem limite.
    #[serde(default)]
    pub max_guests: usize,
    /// Os nós são a lista que o servidor mandou: quem não está nela já não tem acordo.
    #[serde(default)]
    pub listed: bool,
}

/// Para onde vai o que se toca na placa «Bindnet»; sem nada escolhido, para todos os nós ligados.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SoundGroup {
    /// Usar a placa «Bindnet» como saída deste computador.
    pub enabled: bool,
    /// Muda de cada vez que a pessoa liga ou desliga no Bindnet: só então se mexe na saída do sistema.
    pub turn: i64,
    pub outputs: Vec<String>,
    pub nodes: Vec<String>,
}

/// Célula na grelha, com o monitor principal deste computador em (0, 0).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Spot {
    pub x: i64,
    pub y: i64,
}

pub type Cells = std::collections::BTreeMap<String, Spot>;

/// Um nó com acordo de controle válido, como o painel o descreve.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub name: String,
    pub mobile: bool,
    /// `send`: controlo-o; `receive`: controla-me; `both`.
    pub mode: String,
    pub screen: bool,
    /// Só vê: os gestos dele não contam aqui.
    pub view_only: bool,
    pub enabled: bool,
    pub side: String,
    pub position: i64,
    /// Célula de cada monitor dele, quando estão separados.
    pub screens: Cells,
    /// Célula na grelha, com este computador em (0, 0).
    pub x: i64,
    pub y: i64,
    /// Células que ocupa para a direita e para baixo (0 = uma).
    pub w: i64,
    pub h: i64,
    pub clipboard: bool,
    /// Copiar e colar ficheiros: permissão à parte da do texto; ausente = desligada.
    pub clipboard_files: bool,
    pub adb_serial: String,
    /// Percentagem aplicada ao movimento enviado; 0 = automática.
    pub pointer_speed: u32,
    pub key: String,
    pub issuer: bool,
    pub hosts: Vec<String>,
    pub view: i64,
    /// Ecrã externo, visto deste computador: `send` (ele é um monitor meu),
    /// `receive`, `both` ou vazio.
    pub display: String,
    /// Cresce a cada «Projetar».
    pub project: i64,
    /// Cresce a cada «Projetar neste monitor» no painel (BindScreen); nunca se confunde
    /// com `project` acima (esse e' «Estender»: este computador como monitor do outro).
    pub screen_project: i64,
    /// Monitor escolhido para `screen_project`; vazio = devolver o monitor a este computador.
    pub screen_project_monitor: String,
    /// Carimbo novo: o outro computador conferiu o PIN e pode repor-se.
    pub restore_approved: u64,
    /// «Repor a sessão» ligado no acordo deste nó.
    #[serde(default)]
    pub restore: bool,
    /// Último pedido do painel para ligar ou desligar a depuração do celular.
    pub debug_ask: Option<crate::hub::DebugAsk>,
    /// Quando tem de voltar a mostrar o PIN ou a senha daqui; ausente = nunca.
    pub session: Option<SessionRule>,
    /// Lado deste ecrã onde o monitor extra deve ficar.
    pub monitor_side: String,
    /// Célula da grelha onde o monitor extra foi posto; (0, 0) = sem célula.
    pub monitor_x: i64,
    pub monitor_y: i64,
    pub monitor_w: i64,
    pub monitor_h: i64,
    /// Meios por onde se aceita cada sessão; vazio = o valor por defeito.
    pub control_media: Vec<String>,
    pub display_media: Vec<String>,
}

impl Node {
    pub fn controls_me(&self) -> bool {
        self.mode == "receive" || self.mode == "both"
    }

    /// Os gestos dele valem neste computador.
    pub fn drives_me(&self) -> bool {
        self.controls_me() && !self.view_only
    }

    /// Há alguma área de transferência a partilhar (texto ou ficheiros).
    pub fn syncs(&self) -> bool {
        self.clipboard || self.clipboard_files
    }

    pub fn is_mine_to_control(&self) -> bool {
        self.mode == "send" || self.mode == "both"
    }

    /// Há uma sessão que o deixa mostrar uma extensão deste ecrã.
    pub fn shows_mine(&self) -> bool {
        self.display == "send" || self.display == "both"
    }

    /// Há uma sessão que o deixa usar o ecrã e o som deste computador.
    pub fn uses_mine(&self) -> bool {
        self.display == "receive" || self.display == "both"
    }

    pub fn rules(&self) -> Rules {
        Rules { control: Media::mine(&self.control_media), display: Media::mine(&self.display_media) }
    }

    pub fn secret(&self) -> Option<Secret> {
        Some(Secret { id: hex(&self.id.replace('-', ""))?, key: hex(&self.key)?, issuer: self.issuer })
    }
}

fn hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let bytes: Option<Vec<u8>> = (0..text.len()).step_by(2).map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok()).collect();
    bytes?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_panel_says() {
        let line = r#"{"config":{"name":"PC","dir":"/tmp","nodes":[{"id":"00112233-4455-6677-8899-aabbccddeeff","name":"B","mobile":false,
            "id2":1,"mode":"both","minutes":0,"screen":true,"state":"active","enabled":true,"side":"right","position":0,"clipboard":true,"adbSerial":"x",
            "expiresAt":null,"key":"0101010101010101010101010101010101010101010101010101010101010101","issuer":true,"hosts":["10.0.0.2"],"view":1}]}}"#;
        let Ask::Config(config) = serde_json::from_str(line).unwrap() else { panic!() };
        let node = &config.nodes[0];
        assert!(node.controls_me() && node.is_mine_to_control() && node.adb_serial == "x");
        assert!(!node.shows_mine());
        assert!(Node { display: "send".into(), ..Node::default() }.shows_mine());
        let secret = node.secret().unwrap();
        assert_eq!((secret.id[15], secret.key[31]), (0xff, 1));
        assert!(Node { key: "zz".into(), ..node.clone() }.secret().is_none());
        assert!(matches!(serde_json::from_str(r#"{"cancel":{"id":"q"}}"#), Ok(Ask::Cancel { .. })));
    }
}
