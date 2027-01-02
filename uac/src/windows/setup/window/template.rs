//! O modelo da janela, na memória: assim não é preciso um compilador de recursos.
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const TEXT: i32 = 10;
pub const CODE: i32 = 11;

const BUTTON: u16 = 0x80;
const EDIT: u16 = 0x81;
const LABEL: u16 = 0x82;

/// `SS_NOPREFIX`: um «&» é um «&».
const NO_PREFIX: u32 = 0x80;

/// Em unidades de janela, que crescem com a letra.
const SIZE: [u16; 2] = [270, 152];

fn text(all: &mut Vec<u16>, text: &str) {
    all.extend(text.encode_utf16().chain([0]));
}

fn long(all: &mut Vec<u16>, value: u32) {
    all.extend([value as u16, (value >> 16) as u16]);
}

/// Quatro em quatro bytes: cada controlo começa alinhado, e o vetor é de 32 bits por isso mesmo.
pub fn template(said: &str) -> Vec<u32> {
    let mut all = vec![];
    long(&mut all, WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME as u32 | DS_CENTER as u32 | DS_SETFONT as u32 | DS_SETFOREGROUND as u32);
    long(&mut all, WS_EX_TOPMOST);
    all.extend([4, 0, 0, SIZE[0], SIZE[1], 0, 0]);
    text(&mut all, "Bindnet: permitir UAC na projeção");
    all.push(9);
    text(&mut all, "Segoe UI");
    let mut item = |style: u32, extra: u32, [x, y, width, height]: [u16; 4], id: i32, class: u16, said: &str| {
        all.resize(all.len().next_multiple_of(2), 0);
        long(&mut all, style | WS_CHILD | WS_VISIBLE);
        long(&mut all, extra);
        all.extend([x, y, width, height, id as u16, 0xffff, class]);
        text(&mut all, said);
        all.push(0);
    };
    item(NO_PREFIX, 0, [12, 10, 246, 88], TEXT, LABEL, said);
    item(WS_TABSTOP | WS_BORDER | ES_NUMBER as u32 | ES_CENTER as u32, 0, [85, 102, 100, 15], CODE, EDIT, "");
    item(WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, [122, 130, 66, 15], IDOK, BUTTON, "Permitir UAC");
    item(WS_TABSTOP, 0, [192, 130, 66, 15], IDCANCEL, BUTTON, "Cancelar");
    all.resize(all.len().next_multiple_of(2), 0);
    all.as_chunks::<2>().0.iter().map(|[low, high]| u32::from(*low) | u32::from(*high) << 16).collect()
}
