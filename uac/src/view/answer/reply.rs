//! As respostas de quem vê, em poucos bytes: cabem todas no mesmo tamanho cifrado.
use crate::Key;

const SHOWN: u8 = 1;
const ARM: u8 = 2;
const CLICK: u8 = 3;
const KEY: u8 = 4;
const LEAVE: u8 = 5;

/// O que se manda ao ajudante. Os números são os da última imagem mostrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Shown(u32),
    /// «Responder», fora da imagem e com tudo largado.
    Arm(u32),
    /// Carregar e largar no mesmo sítio, em píxeis da imagem.
    Click(u32, u16, u16),
    /// Carregar e largar uma das três teclas.
    Press(u32, Key),
    /// «Respondo lá», ou a janela fechou.
    Leave,
}

impl Reply {
    pub fn write(self) -> Vec<u8> {
        let (kind, number, rest) = match self {
            Self::Shown(number) => (SHOWN, number, vec![]),
            Self::Arm(number) => (ARM, number, vec![]),
            Self::Click(number, x, y) => (CLICK, number, [x.to_be_bytes(), y.to_be_bytes()].concat()),
            Self::Press(number, key) => (KEY, number, vec![key as u8]),
            Self::Leave => return vec![LEAVE],
        };
        [&[kind][..], &number.to_be_bytes(), &rest].concat()
    }

    pub(super) fn read(content: &[u8]) -> Option<Self> {
        let (kind, rest) = content.split_first()?;
        if *kind == LEAVE {
            return rest.is_empty().then_some(Self::Leave);
        }
        let (number, rest) = rest.split_first_chunk::<4>()?;
        let number = u32::from_be_bytes(*number);
        Some(match (*kind, rest) {
            (SHOWN, []) => Self::Shown(number),
            (ARM, []) => Self::Arm(number),
            (CLICK, &[x1, x0, y1, y0]) => Self::Click(number, u16::from_be_bytes([x1, x0]), u16::from_be_bytes([y1, y0])),
            (KEY, &[key]) => Self::Press(number, *[Key::Enter, Key::Escape, Key::Tab].get(usize::from(key))?),
            _ => return None,
        })
    }
}
