use serde::{Deserialize, Serialize};

mod abilities;
pub use abilities::Abilities;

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
    /// A chave pública (64 hex) com que quem controla assina para este computador; só a um Windows.
    /// Não vale nada sozinha: quem a autoriza é a pessoa à frente dele, comparando a impressão.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub uac_key: String,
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
    /// O arranque do agente de quem se apresenta; um Bindnet antigo não o diz.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub boot: String,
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
    /// «Copiar e colar ficheiros» ligado para este nó: quem arrasta sabe antes de largar. Um
    /// Bindnet antigo não o diz.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub takes_files: Option<bool>,
    /// Um celular cuja depuração se pode pedir daqui: «on» ou «off».
    #[serde(skip_serializing_if = "String::is_empty")]
    pub adb: String,
    #[serde(flatten)]
    pub can: Abilities,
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
    /// Quem vê desenha a sua própria seta: a imagem vai sem ela, e diz-se a forma em `cursor`.
    /// Quem não souber fazê-lo ignora o campo e a seta continua na imagem.
    pub pointer: bool,
    /// «Projetar neste monitor»: quem mostra sabe-o e pode pará-la. Um par antigo ignora o campo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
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

fn is_zero(value: &u8) -> bool {
    *value == 0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewInfo {
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// Segundos ao fim dos quais o aviso sai sozinho; 0 = fica.
    #[serde(skip_serializing_if = "is_zero")]
    pub gone: u8,
    /// A forma da seta de quem mostra, pelo nome que o CSS lhe dá; vem só se a imagem não a traz.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cursor: String,
    /// A janela deixou de ter razão de ser: a página fecha-a.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub close: bool,
    /// Quem estende pede o estado da janela do monitor extra; só a quem disse `window_state`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub window: String,
    /// Só do agente para a janela local de «Projetar neste monitor»: como sair dela.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// Idem, com a ligação caída: segundos que faltam para a projeção acabar sozinha.
    #[serde(skip_serializing_if = "is_no_countdown")]
    pub countdown: u32,
    /// O ecrã seguro (UAC ou bloqueio) está à frente e não vai na imagem: segundos que o aviso dura sem
    /// outro; 0 = acabou. Repete-se enquanto durar, e um visor antigo ignora-o.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unseen: Option<u8>,
    /// Com `unseen`: o que está à frente é o bloqueio, e não um UAC.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

fn is_no_countdown(seconds: &u32) -> bool {
    *seconds == 0
}

/// Serve OFFER, ANSWER e END.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileNotice {
    pub id: u32,
    pub name: String,
    pub size: u64,
    pub error: String,
    /// Faz parte de um lote da área de transferência de ficheiros; só a quem disse `copies_files`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<Clip>,
}

/// Que lote e que parte dele: a 0 é a lista (nomes e tamanhos), as outras os ficheiros dela.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub batch: u32,
    pub entry: u32,
    /// Largado na borda: guarda-se nas Transferências e não na área de transferência. Só a quem
    /// disse `drops`; ausente = lote de copiar e colar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dropped: bool,
    /// Vem de um arrasto que atravessou: espera em `remote-drops` para continuar lá o arrasto.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub carried: bool,
    /// A imagem copiada, em PNG, inteira numa só parte. Só a quem disse `copies_images`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub image: bool,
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
    fn a_clipboard_offer_is_optional() {
        let old: FileNotice = serde_json::from_str(r#"{"id":1,"name":"a","size":2,"error":""}"#).unwrap();
        assert_eq!(old.clip, None);
        assert!(!String::from_utf8(encode(&old)).unwrap().contains("clip"));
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
