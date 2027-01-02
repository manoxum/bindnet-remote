use serde::{Deserialize, Serialize};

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
    /// Recebe e envia a área de transferência de ficheiros (`FileNotice::clip`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub copies_files: bool,
    /// Recebe e envia a imagem copiada (`Clip::image`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub copies_images: bool,
    /// Aceita cada cópia feita no outro, sem a pedir.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shares_copies: bool,
    /// Guarda nas Transferências um lote largado na borda (`Clip::dropped`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drops: bool,
    /// Continua aqui um arrasto de ficheiros que atravessou a borda (CARRY, `Clip::carried`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub carries: bool,
    /// Atravessa ficheiros por referência: um ícone segue o ponteiro e só se envia ao largar.
    pub ghost: bool,
    /// Mostra a miniatura do que atravessa (CARRY 7).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub previews: bool,
    /// Mostra as portas por onde o que lá está à vista pode seguir (CARRY 8).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ways: bool,
    /// Mostrado num monitor de outro, mostra as portas que esse monitor tem na grelha dele (CARRY 9 e 10).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shown_ways: bool,
    /// Ao mostrar outro, leva com o rato o que lá se arrasta até uma porta (CARRY 4 de dentro da projeção).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub takes_out: bool,
    /// Mostra o esqueleto de uma janela que atravessa e põe o visor onde for largado (CARRY 5 e 6).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub window_ghost: bool,
    /// Recomeça um arrasto que ofereceu, quando o rato volta com ele (CARRY 1 com o lote da oferta).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drag_resumes: bool,
    /// O mesmo para o esqueleto de uma janela que o rato dele trouxe e volta a levar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub window_resumes: bool,
    /// Sabe mostrar uma janela solta de outro nó (WINDOW_OPEN).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub windows: bool,
    /// Sabe ser a origem de uma janela solta.
    #[serde(skip_serializing_if = "not_a_source")]
    pub window_source: bool,
    /// Como origem, muda o tamanho da janela quando o destino o pede (WINDOW_RESIZE).
    #[serde(skip_serializing_if = "not_a_source")]
    pub window_resizes: bool,
    /// Como origem, passa a janela solta a um terceiro computador (WINDOW_MOVE).
    #[serde(skip_serializing_if = "not_a_source")]
    pub window_moves: bool,
    /// Mostra no visor de uma janela o ícone da aplicação de origem, que lhe chega num VIEW_INFO.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub window_icons: bool,
    /// Como destino, abre uma janela emprestada pela origem (`Open::granted`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub window_borrows: bool,
    /// Como monitor extra, maximiza a janela, passa-a a ecrã inteiro e restaura-a a pedido.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub window_state: bool,
    /// Mostra o aviso de janela de administrador do outro (BLOCKED).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hears_blocked: bool,
    /// Mostra que há um UAC ou o bloqueio à frente (`ViewInfo::unseen`). O celular não o diz: tomava-o por uma imagem sem tamanho.
    pub shows_unseen: bool,
    /// Enquanto tem teclas ou botões premidos num nó, confirma-os (HELD): sem confirmação, o nó larga-os.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub confirms_held: bool,
    /// Entende o aviso de que o outro vai fechar para atualizar (AWAY).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    /// Assina gestos para os ecrãs de UAC de um Windows que o autorizou (UAC e UAC_GESTURE).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub signs_uac: bool,
    /// O mesmo nas janelas de administrador, com o teclado inteiro.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub signs_windows: bool,
    /// E no ecrã bloqueado, onde o que escreve é o PIN ou a senha.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub signs_lock: bool,
    /// Num UAC daqui, aceita de quem só vê o ecrã um Escape assinado: recusar, nunca aprovar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uac_refusals: bool,
    /// Mostra, na janela da projeção, um UAC de um Windows que o autorizou, e responde-lhe (UAC_VIEW e UAC_ANSWER).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shows_uac: bool,
    /// Aceita, de quem o autorizou, o PIN cifrado que abre este Windows (UNLOCK_PIN e UNLOCK_TOLD).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unlocks: bool,
}

impl Abilities {
    pub const MINE: Abilities = Abilities {
        handshake: crate::wire::pacts::NEW,
        pieces: true,
        parks: true,
        resumes: true,
        copies_files: cfg!(any(target_os = "linux", windows)),
        copies_images: cfg!(any(target_os = "linux", windows)),
        shares_copies: cfg!(any(target_os = "linux", windows)),
        drops: cfg!(any(target_os = "linux", windows)),
        carries: cfg!(any(target_os = "linux", windows)),
        ghost: cfg!(any(target_os = "linux", windows)),
        previews: cfg!(any(target_os = "linux", windows, test)),
        ways: cfg!(any(windows, test)),
        shown_ways: cfg!(any(windows, test)),
        takes_out: cfg!(any(target_os = "linux", windows, test)),
        window_ghost: cfg!(any(target_os = "linux", windows, test)),
        drag_resumes: cfg!(any(target_os = "linux", windows)),
        window_resumes: cfg!(any(target_os = "linux", windows, test)),
        windows: true,
        window_source: crate::appwindow::system::SOURCE,
        window_resizes: crate::appwindow::system::SOURCE,
        window_moves: crate::appwindow::system::SOURCE,
        window_borrows: true,
        window_icons: true,
        window_state: cfg!(any(windows, test)),
        hears_blocked: true,
        shows_unseen: true,
        confirms_held: true,
        away: true,
        signs_uac: cfg!(any(target_os = "linux", windows)),
        signs_windows: cfg!(any(target_os = "linux", windows)),
        signs_lock: cfg!(any(target_os = "linux", windows)),
        uac_refusals: cfg!(any(windows, test)),
        // Só no ramo do ensaio: no «main» continuam desligados até se provar com um Windows verdadeiro.
        shows_uac: cfg!(any(target_os = "linux", windows, test)),
        unlocks: cfg!(any(target_os = "linux", windows, test)),
    };

    /// Lidas de um HELLO.
    pub fn of(hello: &[u8]) -> Abilities {
        serde_json::from_slice(hello).unwrap_or_default()
    }
}

/// Só se anuncia o que este computador, agora, consegue fazer (no Linux depende do GNOME e da
/// autorização dada na instalação).
fn not_a_source(source: &bool) -> bool {
    !*source || !crate::appwindow::system::available()
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}
