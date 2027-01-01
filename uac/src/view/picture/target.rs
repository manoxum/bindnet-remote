//! De que pedido é uma imagem. Um gesto só vale para aquele em que foi dado; o que não se souber é «não é o pedido».
use super::Picture;
use crate::{Desktop, Mode};

/// Um pedido: o `consent.exe`, com a hora a que nasceu (os números de processo repetem-se), e a janela dele.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub process: u32,
    pub born: u64,
    pub window: u64,
}

/// O que o ajudante observa antes e depois de cada captura, e outra vez antes de carregar.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    pub desktop: Desktop,
    /// O dono da janela em foco, se for um `consent.exe` verdadeiro. Pode haver outros à espera: não contam.
    pub focus: Option<Prompt>,
    /// A janela ainda tem o tamanho do ecrã: nasce assim, antes de se desenhar.
    pub covers: bool,
}

impl Watch {
    /// O pedido que está à frente, se não houver nenhuma dúvida.
    pub fn prompt(&self) -> Option<Prompt> {
        self.focus.filter(|_| Mode::Prompt.may_inject(self.desktop) && !self.covers)
    }
}

/// Uma captura e o pedido de onde veio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub(in crate::view) prompt: Prompt,
    pub(in crate::view) picture: Picture,
}

impl Look {
    /// Só conta se, antes e depois de captar, estava à frente o mesmo pedido.
    pub fn taken(before: &Watch, picture: Picture, after: &Watch) -> Option<Self> {
        let prompt = before.prompt()?;
        (after.prompt() == Some(prompt)).then_some(Self { prompt, picture })
    }
}
