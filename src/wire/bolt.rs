//! Desbloquear um Windows com o PIN, entre o agente e a janela nativa da projeção, no mesmo computador. Nunca sai daqui para outro nó.
use zeroize::Zeroizing;

/// O que a janela mostra.
/// Não se imprime: leva a palavra combinada.
#[derive(Clone, PartialEq, Eq)]
pub enum Told {
    /// Se daqui se pode tentar desbloquear este Windows.
    May(bool),
    /// É mesmo esse computador: já se pode escrever. Quantas tentativas restam, e a palavra combinada ao ligar.
    Confirmed(u8, String),
    Opened,
    /// O PIN escreveu-se e não abriu.
    Wrong(u8),
    /// Não se chegou a tentar: alguém mexeu lá, ou o campo não apareceu. 0: não se soube quantas restam.
    Untried(u8),
    /// Ficou sem resposta depois de o PIN sair daqui.
    Unknown,
    /// Não há mais tentativas de longe.
    Spent,
    /// Falta autorizar este computador no Windows.
    Unlinked,
    /// Não respondeu ou não aceitou, e o PIN não chegou a sair daqui.
    Silent,
    /// Só na mesma rede.
    Far,
    /// A identidade do outro computador mudou.
    Identity,
}

/// O que a pessoa fez na janela. Não se imprime: leva o PIN.
#[derive(PartialEq, Eq)]
pub enum Said {
    Leave,
    Open,
    Typed(Zeroizing<Vec<u8>>),
}

impl Told {
    pub fn write(&self) -> Vec<u8> {
        match self {
            Self::May(may) => vec![0, (*may).into()],
            Self::Confirmed(left, word) => [&[1, *left], word.as_bytes()].concat(),
            Self::Opened => vec![2],
            Self::Wrong(left) => vec![3, *left],
            Self::Untried(left) => vec![4, *left],
            Self::Unknown => vec![5],
            Self::Spent => vec![6],
            Self::Unlinked => vec![7],
            Self::Silent => vec![8],
            Self::Far => vec![9],
            Self::Identity => vec![10],
        }
    }
}

impl Said {
    pub fn read(data: Vec<u8>) -> Option<Self> {
        let data = Zeroizing::new(data);
        match data.split_first()? {
            (0, []) => Some(Self::Leave),
            (1, []) => Some(Self::Open),
            (2, pin) if !pin.is_empty() => Some(Self::Typed(Zeroizing::new(pin.to_vec()))),
            _ => None,
        }
    }
}
