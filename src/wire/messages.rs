use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Greeting {
    pub name: String,
    pub os: String,
    pub width: u32,
    pub height: u32,
    /// Aceita ser controlado por este nó agora.
    pub accepts: bool,
    pub addresses: Vec<String>,
    pub bluetooth: String,
    /// Os monitores, quando são mais do que um: cada um pode ter a sua célula.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<Monitor>,
    /// Meios por onde aceita cada sessão; vazio = não o diz, aceita todos.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub control_media: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub display_media: Vec<String>,
    /// Toca o som deste nó sem precisar de mostrar nada (SPEAKER).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub speaker: bool,
    /// Um celular que mostra o próprio ecrã sem cabo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shares_screen: bool,
    /// O que falta num celular para se deixar controlar («accessibility», «switch»).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lacks: String,
    /// O ecrã apagou: código a provar com o PIN ou a senha do Bindnet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gate: String,
    /// Um celular com o app à vista, que tem onde mostrar imagem; as versões antigas dizem-no só
    /// pela largura.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watching: Option<bool>,
    /// Sabe abrir um canal por UDP ao lado do de TCP.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub udp: bool,
    /// Desenha o cursor de cada pessoa (CROWD e CURSORS).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cursors: bool,
    /// Volta para casa quando lho pedem (SENT_HOME).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub yields: bool,
    #[serde(flatten)]
    pub can: Abilities,
}

/// O que a ligação deste lado sabe fazer. Só se usa com quem também o disse; uma versão antiga não
/// diz nada e fica como sempre esteve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Abilities {
    /// A versão mais nova do aperto de mão; ausente = 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub handshake: u8,
    /// Junta molduras que chegam em pedaços (PIECE).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pieces: bool,
    /// Aceita o Bluetooth de reserva quase sem medidas, com outro meio aberto.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub parks: bool,
    /// Conta os gestos (RESUME): os que ficaram a meio podem repetir-se sem se fazerem duas vezes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resumes: bool,
}

impl Abilities {
    pub const MINE: Abilities = Abilities { handshake: super::pacts::NEW, pieces: true, parks: true, resumes: true };

    /// Lidas de um HELLO.
    pub fn of(hello: &[u8]) -> Abilities {
        serde_json::from_slice(hello).unwrap_or_default()
    }
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

/// Um monitor, físico ou virtual, em píxeis lógicos do ambiente de trabalho.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewRequest {
    pub width: u32,
    pub fps: u32,
    pub audio: bool,
    /// Altura do aparelho que vê; só conta com `extend`.
    pub height: u32,
    /// Em vez do ecrã principal, um monitor virtual novo com o tamanho de quem vê.
    pub extend: bool,
}

impl ViewRequest {
    /// Tamanho do monitor virtual, em píxeis pares e dentro do que se codifica bem.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn monitor(&self) -> (u32, u32) {
        let width = self.width.clamp(640, 3840);
        let height = if self.height == 0 { width * 9 / 16 } else { self.height };
        (width & !1, height.clamp(360, 2400) & !1)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewInfo {
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// A janela deixou de ter razão de ser: a página fecha-a.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub close: bool,
}

/// Serve OFFER, ANSWER e END.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileNotice {
    pub id: u32,
    pub name: String,
    pub size: u64,
    pub error: String,
}

pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_node_says_nothing_about_what_it_can_do() {
        assert_eq!(Abilities::of(br#"{"name":"antigo","udp":true}"#), Abilities::default());
        assert_eq!(Abilities::of(b"isto"), Abilities::default());
        let hello = encode(&Greeting { can: Abilities::MINE, ..Greeting::default() });
        assert_eq!(Abilities::of(&hello), Abilities::MINE);
        assert_eq!(serde_json::from_slice::<Greeting>(&hello).unwrap().can, Abilities::MINE);
        assert!(!String::from_utf8(encode(&Greeting::default())).unwrap().contains("handshake"));
    }

    #[test]
    fn monitor_size_follows_the_viewer() {
        let phone = ViewRequest { width: 1920, height: 864, extend: true, ..ViewRequest::default() };
        assert_eq!(phone.monitor(), (1920, 864));
        // Um aparelho que não diga a altura fica em 16:9.
        let old: ViewRequest = serde_json::from_str(r#"{"width":1280,"fps":30,"audio":true}"#).unwrap();
        assert_eq!((old.extend, old.monitor()), (false, (1280, 720)));
    }
}
