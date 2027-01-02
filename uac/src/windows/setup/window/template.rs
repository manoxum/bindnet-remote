//! O modelo da janela, na memória: assim não é preciso um compilador de recursos. Ecrã B de `autorizar-uac-e-pin`.
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const TEXT: i32 = 10;
pub const CODE: i32 = 11;
pub const VIEW: i32 = 12;
pub const NEAR: i32 = 13;
pub const FAR: i32 = 14;
pub const VIEW_RISK: i32 = 15;
pub const UNLOCK: i32 = 16;
pub const UNLOCK_RISK: i32 = 17;
/// O que se diz por cima do código.
pub const ASK: i32 = 18;
const STILL: [i32; 5] = [20, 21, 22, 23, 24];
/// O que se escolhe, e que sai quando acaba.
pub const CHOICES: [i32; 13] = [VIEW, NEAR, FAR, VIEW_RISK, UNLOCK, UNLOCK_RISK, ASK, CODE, STILL[0], STILL[1], STILL[2], STILL[3], STILL[4]];

const BUTTON: u16 = 0x80;
const EDIT: u16 = 0x81;
const LABEL: u16 = 0x82;

/// `SS_NOPREFIX`: um «&» é um «&». `SS_ETCHEDHORZ`: uma linha.
const NO_PREFIX: u32 = 0x80;
const LINE: u32 = 0x10;

/// Em unidades de janela, que crescem com a letra.
const SIZE: [u16; 2] = [290, 222];

fn text(all: &mut Vec<u16>, text: &str) {
    all.extend(text.encode_utf16().chain([0]));
}

fn long(all: &mut Vec<u16>, value: u32) {
    all.extend([value as u16, (value >> 16) as u16]);
}

/// Quatro em quatro bytes: cada controlo começa alinhado, e o vetor é de 32 bits por isso mesmo.
pub fn template() -> Vec<u32> {
    const COUNT: u16 = 16;
    let mut all = vec![];
    long(&mut all, WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME as u32 | DS_CENTER as u32 | DS_SETFONT as u32 | DS_SETFOREGROUND as u32);
    long(&mut all, WS_EX_TOPMOST);
    all.extend([COUNT, 0, 0, SIZE[0], SIZE[1], 0, 0]);
    text(&mut all, "Bindnet: autorizar outro computador");
    all.push(9);
    text(&mut all, "Segoe UI");
    let mut made = 0;
    let mut item = |style: u32, [x, y, width, height]: [u16; 4], id: i32, class: u16, said: &str| {
        made += 1;
        all.resize(all.len().next_multiple_of(2), 0);
        long(&mut all, style | WS_CHILD | WS_VISIBLE);
        long(&mut all, 0);
        all.extend([x, y, width, height, id as u16, 0xffff, class]);
        text(&mut all, said);
        all.push(0);
    };
    let (check, radio) = (WS_TABSTOP | BS_AUTOCHECKBOX as u32, BS_AUTORADIOBUTTON as u32);
    // Alto, por baixo do resto: no fim é ele que diz como correu.
    item(NO_PREFIX, [12, 10, 266, 12], TEXT, LABEL, "O que pode fazer neste quem usar o outro computador");
    item(check | WS_GROUP, [12, 28, 266, 11], VIEW, BUTTON, "Responder a pedidos de administrador (UAC)");
    item(NO_PREFIX, [24, 40, 254, 10], STILL[0], LABEL, "Vê o pedido na projeção e carrega em «Sim» ou «Não».");
    item(radio | WS_TABSTOP | WS_GROUP, [24, 52, 90, 11], NEAR, BUTTON, "Só na rede local");
    item(radio, [120, 52, 120, 11], FAR, BUTTON, "Também pela internet");
    item(NO_PREFIX, [24, 66, 254, 10], VIEW_RISK, LABEL, "Quem o controlar pode tornar-se administrador deste computador.");
    item(LINE, [12, 82, 266, 1], STILL[1], LABEL, "");
    item(check | WS_GROUP, [12, 90, 266, 11], UNLOCK, BUTTON, "Desbloquear o ecrã com o PIN");
    item(NO_PREFIX, [24, 102, 254, 10], STILL[2], LABEL, "O PIN escreve-se lá. Só na rede local, 3 tentativas por bloqueio.");
    item(NO_PREFIX, [24, 114, 254, 10], UNLOCK_RISK, LABEL, "Quem o controlar e souber o PIN pode abrir este computador.");
    item(LINE, [12, 130, 266, 1], STILL[3], LABEL, "");
    item(NO_PREFIX | WS_GROUP, [12, 138, 266, 10], ASK, LABEL, "À espera do outro computador…");
    item(WS_TABSTOP | WS_BORDER | ES_NUMBER as u32 | ES_CENTER as u32, [12, 151, 266, 15], CODE, EDIT, "");
    item(NO_PREFIX, [12, 169, 266, 10], STILL[4], LABEL, "8 algarismos. Só fica autorizado o que está marcado aqui.");
    item(WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON as u32, [212, 200, 66, 15], IDOK, BUTTON, "Autorizar");
    item(WS_TABSTOP, [142, 200, 66, 15], IDCANCEL, BUTTON, "Cancelar");
    assert_eq!(made, COUNT);
    all.resize(all.len().next_multiple_of(2), 0);
    all.as_chunks::<2>().0.iter().map(|[low, high]| u32::from(*low) | u32::from(*high) << 16).collect()
}
