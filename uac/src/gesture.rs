//! Um gesto, em 6 bytes. Só o que responde a um UAC: apontar, carregar, rodar e três teclas.
//! Não há como escrever texto, por isso nenhuma senha passa por aqui.
pub(crate) const SIZE: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Deslocamento do rato.
    Move(i16, i16),
    /// 0 esquerdo, 1 direito, 2 do meio.
    Button(u8, bool),
    /// Roda: horizontal (positivo para a direita) e vertical (positivo desce), 120 por passo.
    Wheel(i16, i16),
    Key(Key, bool),
}

impl Gesture {
    /// Um gesto que aciona: premir um botão ou uma tecla.
    pub(crate) fn presses(&self) -> bool {
        matches!(self, Self::Button(_, true) | Self::Key(_, true))
    }

    pub(crate) fn encode(&self) -> [u8; SIZE] {
        let (kind, down, a, b) = match *self {
            Self::Move(x, y) => (0, false, x, y),
            Self::Button(button, down) => (1, down, i16::from(button), 0),
            Self::Wheel(x, y) => (2, false, x, y),
            Self::Key(key, down) => (3, down, key as i16, 0),
        };
        let ([a0, a1], [b0, b1]) = (a.to_be_bytes(), b.to_be_bytes());
        [kind, down.into(), a0, a1, b0, b1]
    }

    /// Só a forma canónica: o que sobra tem de ser zero.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let &[kind, down, a0, a1, b0, b1] = bytes else { return None };
        let (a, b, pressed) = (i16::from_be_bytes([a0, a1]), i16::from_be_bytes([b0, b1]), down == 1);
        let gesture = match kind {
            0 => Self::Move(a, b),
            1 => Self::Button(u8::try_from(a).ok().filter(|button| *button <= 2)?, pressed),
            2 => Self::Wheel(a, b),
            3 => Self::Key(*[Key::Enter, Key::Escape, Key::Tab].get(usize::try_from(a).ok()?)?, pressed),
            _ => return None,
        };
        (gesture.encode()[..] == *bytes).then_some(gesture)
    }
}
