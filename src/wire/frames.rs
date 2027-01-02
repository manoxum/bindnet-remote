//! Tipos de moldura e conteúdos binários. Inteiros em big-endian.

pub use super::resume::{Resume, read_resume, resume};
pub use super::side::{Side, enter, read_enter};

pub const HELLO: u8 = 1;
pub const PING: u8 = 2;
pub const PONG: u8 = 3;
/// A seguir vem outra chave (só na versão 2 do aperto de mão; nunca sai de `sealed`).
pub const RENEW: u8 = 4;
/// Parte de uma moldura grande (ver link/channel/pieces.rs); só a quem disse saber juntá-las.
pub const PIECE: u8 = 5;
pub const ENTER: u8 = 10;
pub const LEAVE: u8 = 11;
pub const MOTION: u8 = 12;
pub const BUTTON: u8 = 13;
pub const SCROLL: u8 = 14;
pub const KEY: u8 = 15;
pub const HELD: u8 = 16;
pub const TEXT: u8 = 17;
/// O controle passou para este canal, a partir do gesto com este número.
pub const RESUME: u8 = 18;
pub const CLIPBOARD: u8 = 20;
pub const CLIPBOARD_REQUEST: u8 = 21;
pub const OFFER: u8 = 30;
pub const ANSWER: u8 = 31;
pub const CHUNK: u8 = 32;
pub const ACK: u8 = 33;
pub const END: u8 = 34;
pub const VIEW: u8 = 40;
pub const VIEW_STOP: u8 = 41;
pub const VIEW_INFO: u8 = 42;
pub const VIDEO: u8 = 43;
pub const AUDIO: u8 = 44;
pub const POINTER: u8 = 45;
/// O computador principal pede ao outro nó que se torne um monitor extra dele.
pub const SHOW_MONITOR: u8 = 46;
/// Som para tocar no outro nó sem projetar nada (igual a AUDIO).
pub const SPEAKER: u8 = 47;
/// Ligações a serviços levadas pelos canais (ver tunnel/).
pub const TUNNEL_DATA: u8 = 50;
pub const TUNNEL_ACK: u8 = 51;
pub const TUNNEL_RESET: u8 = 52;

/// Abrir um canal por UDP ao lado deste (ver udp/). O 62 só existe dentro desse canal.
pub const UDP_OFFER: u8 = 60;
pub const UDP_ANSWER: u8 = 61;

/// Origem → destino: «mostra uma janela minha» (appwindow/). Só a quem disse `windows` no HELLO.
pub const WINDOW_OPEN: u8 = 70;
/// Destino → origem: o novo tamanho da janela, em píxeis (u16 largura, u16 altura). Só a quem disse
/// `window_resizes`.
pub const WINDOW_RESIZE: u8 = 71;
/// Há um UAC no nó controlado e este responde-lhe (o desafio de `bindnet-uac`); vazio: saiu. Só a
/// quem disse `signs_uac`.
pub const UAC: u8 = 78;
/// Um gesto assinado para esse UAC.
pub const UAC_GESTURE: u8 = 79;
/// A visão de um UAC do nó controlado, cifrada pelo `bindnet-uac` dele: a oferta, e depois os pedaços; vazio: acabou. Só
/// a quem disse `shows_uac`.
pub const UAC_VIEW: u8 = 80;
/// A resposta à oferta, e depois o que a pessoa faz; vazio: não pode, ou já não vê.
pub const UAC_ANSWER: u8 = 81;
/// Ligar quem vê: o passo no primeiro byte (`hub/uac/enrol`), e o resto é do `bindnet-uac` e de quem vai ver.
pub const UAC_ENROL: u8 = 82;
/// Desbloquear com o PIN (`docs/SoT/lock-view.md`), de quem controla: o pedido de uma oferta ou o PIN cifrado para o `bindnet-uac`. Só a
/// quem disse `unlocks`.
pub const UNLOCK_PIN: u8 = 83;
/// Do Windows a quem controla: a oferta ou o resultado, cifrado. Vazio: não aceite. Não quer dizer que o PIN esteja errado: pede-se outra
/// oferta, e é ela que diz quantas tentativas restam.
pub const UNLOCK_TOLD: u8 = 84;
/// Há (1) ou deixou de haver (0) em foco uma janela que recusa os gestos. Só a quem disse `hears_blocked`.
pub const BLOCKED: u8 = 72;
/// Um arrasto de ficheiros atravessou com o botão premido (`1`) ou foi cancelado (`0`), seguido do
/// número do lote (4 bytes). Só a quem disse `carries`.
pub const CARRY: u8 = 73;
/// Quem mostra uma janela solta → origem: «passa-a a outro computador» (JSON `to`: o `boot` dele).
/// Só a quem disse `window_moves`; a imagem nunca passa por quem pede.
pub const WINDOW_MOVE: u8 = 76;
/// Ligar ou desligar a depuração de um celular que anunciou `adb` (JSON `id`, `on`), e a resposta
/// dele (JSON `id`, `result`).
pub const DEBUG_SET: u8 = 74;
pub const DEBUG_ANSWER: u8 = 75;
/// «Vou fechar para atualizar»: quem o recebe diz isso em vez de «não está ligado». Só a quem disse `away`.
pub const AWAY: u8 = 77;

/// Quem está cá, em JSON, e onde está o cursor de cada um (ver crowd.rs). Só para quem os anuncia.
pub const CROWD: u8 = 120;
pub const CURSORS: u8 = 121;
/// Só daqui para a janela aberta neste computador: vazio se o nó se deixa controlar, senão porquê.
pub const MAY_CONTROL: u8 = 122;
/// Voltar a entrar depois de o ecrã apagar (`hub/unlock`), e a resposta: 0 entrou, 1 errado,
/// 2 tentativas a mais, 3 não acendeu, 4 o PIN só serve perto.
pub const UNLOCK: u8 = 123;
pub const UNLOCKED: u8 = 124;
/// Só para a janela daqui: 1 se falta escrever o PIN ou a senha do Bindnet.
pub const LOCKED: u8 = 125;
/// Só para a janela daqui: 1 se a imagem não traz ponteiro nenhum (um celular pelo cabo).
pub const BLIND: u8 = 126;

/// Só entre o agente e a janela daqui: 1 se há um UAC que ela pode recusar, 0 se já não; da janela, vazio: recusar.
pub const UAC_REFUSE: u8 = 131;

/// Só para a janela daqui, em JSON: o meio por onde vem a imagem (`by`) e a latência dele (`ms`).
pub const PATH: u8 = 132;
/// Do agente à janela nativa deste computador: o pedido de UAC que se vê, em `wire/pane.rs`.
pub const UAC_SEEN: u8 = 133;
/// Da janela nativa ao agente: que sabe mostrar pedidos, ou o que a pessoa fez num.
pub const UAC_REPLY: u8 = 134;
/// Só entre o agente e a janela nativa: 1 se daqui se pode pedir para ver os UAC desse Windows; da janela, vazio: pedir.
pub const UAC_LINK: u8 = 135;
/// Só entre o agente e a janela nativa, para desbloquear um Windows com o PIN (`wire/bolt.rs`): o que se mostra, e o que a pessoa fez.
pub const UNLOCK_SEEN: u8 = 136;
pub const UNLOCK_ASK: u8 = 137;

/// Quem está sentado mexeu no seu rato: o ponteiro do outro volta para casa. Só a quem disse `yields`.
pub const SENT_HOME: u8 = 127;
/// Por onde se chega a este nó pela internet, sem passar pelo gateway (ver direct/).
pub const ROUTES: u8 = 140;

/// Maior moldura cifrada aceite.
pub const MAX_FRAME: usize = 4 << 20;
pub const MAX_CLIPBOARD: usize = 1 << 20;

pub fn motion(dx: f32, dy: f32) -> Vec<u8> {
    [dx.to_be_bytes(), dy.to_be_bytes()].concat()
}

pub fn read_motion(data: &[u8]) -> Option<(f32, f32)> {
    let (x, y) = halves(data)?;
    let (dx, dy) = (f32::from_be_bytes(x), f32::from_be_bytes(y));
    (dx.is_finite() && dy.is_finite()).then_some((dx, dy))
}

fn halves(data: &[u8]) -> Option<([u8; 4], [u8; 4])> {
    (data.len() == 8).then(|| (data[..4].try_into().unwrap(), data[4..].try_into().unwrap()))
}

pub fn scroll(dx: i32, dy: i32) -> Vec<u8> {
    [dx.to_be_bytes(), dy.to_be_bytes()].concat()
}

pub fn read_scroll(data: &[u8]) -> Option<(i32, i32)> {
    let (x, y) = halves(data)?;
    Some((i32::from_be_bytes(x), i32::from_be_bytes(y)))
}

/// Serve KEY e BUTTON.
pub fn code(code: u16, down: bool) -> Vec<u8> {
    let [a, b] = code.to_be_bytes();
    vec![a, b, down as u8]
}

pub fn read_code(data: &[u8]) -> Option<(u16, bool)> {
    let &[a, b, down] = data else { return None };
    Some((u16::from_be_bytes([a, b]), down != 0))
}

pub fn codes(codes: impl IntoIterator<Item = u16>) -> Vec<u8> {
    codes.into_iter().flat_map(u16::to_be_bytes).collect()
}

pub fn read_codes(data: &[u8]) -> Vec<u16> {
    data.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect()
}

pub fn read_pointer(data: &[u8]) -> Option<(u16, u16)> {
    (data.len() == 4).then(|| (u16::from_be_bytes([data[0], data[1]]), u16::from_be_bytes([data[2], data[3]])))
}

pub fn chunk(id: u32, offset: u64, data: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(12 + data.len());
    frame.extend(id.to_be_bytes());
    frame.extend(offset.to_be_bytes());
    frame.extend(data);
    frame
}

/// Serve CHUNK e ACK (sem dados).
pub fn read_chunk(frame: &[u8]) -> Option<(u32, u64, &[u8])> {
    let (id, rest) = frame.split_first_chunk::<4>()?;
    let (offset, data) = rest.split_first_chunk::<8>()?;
    Some((u32::from_be_bytes(*id), u64::from_be_bytes(*offset), data))
}

pub fn video(key: bool, micros: u64, data: &[u8]) -> Vec<u8> {
    [&[key as u8][..], &micros.to_be_bytes(), data].concat()
}

pub fn audio(micros: u64, data: &[u8]) -> Vec<u8> {
    [&micros.to_be_bytes()[..], data].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_input() {
        assert!(read_motion(&motion(f32::NAN, 0.0)).is_none());
        assert!(read_enter(&[9, 0, 0]).is_none());
        assert!(read_chunk(&[0; 11]).is_none());
        assert!(read_code(&[0, 30]).is_none());
        assert_eq!(read_scroll(&scroll(-120, 240)), Some((-120, 240)));
        assert_eq!(read_codes(&codes([29, 272])), [29, 272]);
    }
}
