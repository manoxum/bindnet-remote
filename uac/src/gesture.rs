//! Um gesto, em 6 bytes. A um UAC só chega apontar, carregar, rodar e três teclas: não há como lhe
//! escrever uma senha. O teclado inteiro (`Scan`) é só para as janelas de administrador e para o ecrã
//! de bloqueio (`Mode`). É por aqui que passa o PIN: estes valores nunca se escrevem num registo.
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
    /// Código de varrimento, se leva o prefixo E0, e se está premida.
    Scan(u16, bool, bool),
    /// O que está premido continua premido.
    Hold,
}

/// Se a mensagem só pode recusar um UAC: premir ou largar Escape. Não confere a assinatura; isso é do ajudante.
pub fn refuses(message: &[u8]) -> bool {
    message.len() == crate::GESTURE_SIZE
        && message[0] == crate::GESTURE
        && matches!(Gesture::decode(&message[1 + 16 + 8 + 8..][..SIZE]), Some(Gesture::Key(Key::Escape, _)))
}

/// O que tem de ser do pedido para um gesto contar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Andar com o rato e largar não acionam nada. Largar tem de passar sempre, para nada ficar premido.
    Nowhere,
    /// A janela em foco, que é a que recebe as teclas.
    Focus,
    /// Essa e a que está debaixo do cursor.
    Pointer,
}

impl Gesture {
    pub fn aim(&self) -> Aim {
        match self {
            Self::Button(_, true) | Self::Wheel(..) => Aim::Pointer,
            Self::Key(_, true) | Self::Scan(_, _, true) => Aim::Focus,
            Self::Button(_, false) | Self::Key(_, false) | Self::Scan(_, _, false) | Self::Move(..) | Self::Hold => Aim::Nowhere,
        }
    }

    /// Um gesto que aciona: premir um botão ou uma tecla.
    pub(crate) fn presses(&self) -> bool {
        matches!(self, Self::Button(_, true) | Self::Key(_, true) | Self::Scan(_, _, true))
    }

    /// O premir a que este gesto diz respeito; `None` se não é de premir nem de largar.
    pub(crate) fn pressed(self) -> Option<Self> {
        match self {
            Self::Button(button, _) => Some(Self::Button(button, true)),
            Self::Key(key, _) => Some(Self::Key(key, true)),
            Self::Scan(code, extended, _) => Some(Self::Scan(code, extended, true)),
            Self::Move(..) | Self::Wheel(..) | Self::Hold => None,
        }
    }

    pub(crate) fn lifted(self) -> Option<Self> {
        match self {
            Self::Button(button, _) => Some(Self::Button(button, false)),
            Self::Key(key, _) => Some(Self::Key(key, false)),
            Self::Scan(code, extended, _) => Some(Self::Scan(code, extended, false)),
            Self::Move(..) | Self::Wheel(..) | Self::Hold => None,
        }
    }

    pub(crate) fn encode(&self) -> [u8; SIZE] {
        let (kind, down, a, b) = match *self {
            Self::Move(x, y) => (0, false, x, y),
            Self::Button(button, down) => (1, down, i16::from(button), 0),
            Self::Wheel(x, y) => (2, false, x, y),
            Self::Key(key, down) => (3, down, key as i16, 0),
            Self::Scan(code, extended, down) => (4, down, code as i16, extended.into()),
            Self::Hold => (5, false, 0, 0),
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
            4 => Self::Scan(u16::try_from(a).ok().filter(|code| (1..=0x7F).contains(code))?, b == 1, pressed),
            5 => Self::Hold,
            _ => return None,
        };
        (gesture.encode()[..] == *bytes).then_some(gesture)
    }
}
