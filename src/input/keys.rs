//! Códigos evdev noutros alfabetos: HID (celular) e códigos de varrimento (Windows).

pub const LEFT_CTRL: u16 = 29;
pub const RIGHT_CTRL: u16 = 97;
pub const LEFT_ALT: u16 = 56;
pub const RIGHT_ALT: u16 = 100;
#[cfg(target_os = "linux")]
pub const LEFT_SHIFT: u16 = 42;
#[cfg(target_os = "linux")]
pub const INSERT: u16 = 110;
pub const HOME: u16 = 102;
pub const ESCAPE: u16 = 1;
pub const LEFT_BUTTON: u16 = 272;

/// Ctrl, Shift, Alt, Command/Windows, as teclas que prendem e os botões não se repetem.
pub fn repeats(code: u16) -> bool {
    !(272..0x160).contains(&code) && ![LEFT_CTRL, RIGHT_CTRL, LEFT_ALT, RIGHT_ALT, 42, 54, 58, 69, 70, 125, 126].contains(&code)
}

/// HID (página 7) dos códigos evdev 0 a 127; 0 = sem tecla.
#[rustfmt::skip]
const HID: [u8; 128] = [
    0x00, 0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A, 0x2B,
    0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x28, 0xE0, 0x04, 0x16,
    0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x35, 0xE1, 0x31, 0x1D, 0x1B, 0x06, 0x19,
    0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x55, 0xE2, 0x2C, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E,
    0x3F, 0x40, 0x41, 0x42, 0x43, 0x53, 0x47, 0x5F, 0x60, 0x61, 0x56, 0x5C, 0x5D, 0x5E, 0x57, 0x59,
    0x5A, 0x5B, 0x62, 0x63, 0x00, 0x00, 0x64, 0x44, 0x45, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x58, 0xE4, 0x54, 0x46, 0xE6, 0x00, 0x4A, 0x52, 0x4B, 0x50, 0x4F, 0x4D, 0x51, 0x4E, 0x49, 0x4C,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x00, 0x00, 0x00, 0x00, 0x00, 0xE3, 0xE7, 0x65,
];

pub fn hid(code: u16) -> Option<u8> {
    HID.get(code as usize).copied().filter(|&usage| usage != 0)
}

/// Teclas de multimédia: HID página 12.
pub fn consumer(code: u16) -> Option<u16> {
    Some(match code {
        113 => 0xE2,
        114 => 0xEA,
        115 => 0xE9,
        158 => 0x224,
        163 => 0xB5,
        164 => 0xCD,
        165 => 0xB6,
        172 => 0x223,
        _ => return None,
    })
}

/// evdev → código de varrimento com o prefixo E0; os outros são iguais nos dois lados.
#[cfg(any(windows, test))]
const EXTENDED: [(u16, u16); 24] = [
    (96, 0x1C),
    (97, 0x1D),
    (98, 0x35),
    (99, 0x37),
    (100, 0x38),
    (102, 0x47),
    (103, 0x48),
    (104, 0x49),
    (105, 0x4B),
    (106, 0x4D),
    (107, 0x4F),
    (108, 0x50),
    (109, 0x51),
    (110, 0x52),
    (111, 0x53),
    (113, 0x20),
    (114, 0x2E),
    (115, 0x30),
    (125, 0x5B),
    (126, 0x5C),
    (127, 0x5D),
    (164, 0x22),
    (163, 0x19),
    (165, 0x10),
];

/// Código de varrimento e se leva o prefixo E0.
#[cfg(any(windows, test))]
pub fn scan(code: u16) -> Option<(u16, bool)> {
    match EXTENDED.iter().find(|(evdev, _)| *evdev == code) {
        Some((_, scan)) => Some((*scan, true)),
        None => (1..=88).contains(&code).then_some((code, false)),
    }
}

#[cfg(any(windows, test))]
pub fn from_scan(scan: u16, extended: bool) -> Option<u16> {
    // O que o gancho do Windows relata nem sempre é o par que a tecla tem no teclado.
    match (scan, extended) {
        // Shift direito: vem marcado como estendido.
        (0x36, _) => Some(54),
        // NumLock vem estendido; o mesmo código sem a marca é a tecla Pause.
        (0x45, true) => Some(69),
        (0x45, false) | (0x46, true) => Some(119),
        // Alt com PrintScreen.
        (0x54, false) => Some(99),
        (_, true) => EXTENDED.iter().find(|(_, code)| *code == scan).map(|(evdev, _)| *evdev),
        (_, false) => (1..=88).contains(&scan).then_some(scan),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys() {
        // A, espaço, seta para cima, F12, Ctrl direito.
        assert_eq!([30, 57, 103, 88, 97].map(|code| hid(code).unwrap()), [0x04, 0x2C, 0x52, 0x45, 0xE4]);
        assert_eq!((hid(84), hid(500)), (None, None));
        // O NumLock (69) tem o teste próprio abaixo; o 84 não é tecla.
        for code in (1..=88).filter(|&code| code != 69 && code != 84).chain([96, 100, 111, 125, 163, 165]) {
            let (scan, extended) = scan(code).unwrap();
            assert_eq!(from_scan(scan, extended), Some(code));
        }
    }

    #[test]
    fn what_the_windows_hook_reports_for_special_keys() {
        let told = [(0x2A, false), (0x36, true), (0x1D, false), (0x1D, true), (0x38, false), (0x38, true), (0x5B, true), (0x5D, true)];
        assert_eq!(told.map(|(scan, extended)| from_scan(scan, extended).unwrap()), [42, 54, 29, 97, 56, 100, 125, 127]);
        let odd = [(0x45, true), (0x45, false), (0x46, true), (0x37, true), (0x54, false), (0x3A, false)];
        assert_eq!(odd.map(|(scan, extended)| from_scan(scan, extended).unwrap()), [69, 119, 119, 99, 99, 58]);
        // O Ctrl falso que acompanha o AltGr e os Shifts falsos das setas não são teclas.
        assert_eq!((from_scan(0x21D, false), from_scan(0x2A, true)), (None, None));
    }
}
