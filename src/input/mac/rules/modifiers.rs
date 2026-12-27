//! As teclas modificadoras: no macOS vão em cada evento, e não têm «premir» e «largar».
use crate::input::held::Held;

/// evdev, marca geral e marca do lado (`NX_DEVICE*`).
const MODIFIERS: [(u16, u64, u64); 8] = [
    (42, 0x2_0000, 0x02),
    (54, 0x2_0000, 0x04),
    (29, 0x4_0000, 0x01),
    (97, 0x4_0000, 0x2000),
    (56, 0x8_0000, 0x20),
    (100, 0x8_0000, 0x40),
    (125, 0x10_0000, 0x08),
    (126, 0x10_0000, 0x10),
];
const CAPS_LOCK: u16 = 58;
/// Maiúsculas presas, teclado numérico, Fn e «não juntar»: dizem respeito à tecla ou ao
/// teclado, e não ao que quem controla tem premido.
const OWN: u64 = 0x1_0000 | 0x20_0000 | 0x80_0000 | 0x100;

/// As marcas de um evento: as que já são dele e as do que está premido.
pub fn flags(own: u64, held: &Held) -> u64 {
    MODIFIERS.iter().filter(|(code, ..)| held.contains(&[*code])).fold(own & OWN, |flags, (_, general, side)| flags | general | side)
}

/// O que uma mudança de marcas quer dizer para a tecla que a causou.
pub fn changes(code: u16, flags: u64) -> Vec<(u16, bool)> {
    match MODIFIERS.iter().find(|(modifier, ..)| *modifier == code) {
        Some((_, _, side)) => vec![(code, flags & side != 0)],
        // Só avisa uma vez por toque.
        None if code == CAPS_LOCK => vec![(code, true), (code, false)],
        None => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_is_its_own_key() {
        let mut held = Held::default();
        held.set(42, true);
        held.set(126, true);
        held.set(30, true);
        let both = flags(0x80_0000 | 0x4_0000, &held);
        assert_eq!(both, 0x80_0000 | 0x2_0000 | 0x02 | 0x10_0000 | 0x10, "o Ctrl do evento não é de quem controla");
        assert_eq!((changes(42, both), changes(54, both)), (vec![(42, true)], vec![(54, false)]));
        assert_eq!(changes(CAPS_LOCK, 0), [(58, true), (58, false)]);
        assert!(changes(30, both).is_empty());
    }
}
