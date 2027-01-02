//! O que o ajudante responde a um PIN. Do mesmo tamanho em todos os casos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Opened,
    /// O PIN foi escrito e o Windows não abriu.
    Wrong,
    /// Não se chegou a escrever: o campo não apareceu, ou alguém mexeu no computador. A tentativa fica gasta na mesma.
    Untried,
}

impl Outcome {
    pub(super) fn mark(self) -> u8 {
        match self {
            Self::Opened => 1,
            Self::Wrong => 2,
            Self::Untried => 3,
        }
    }

    pub(super) fn of(mark: u8) -> Option<Self> {
        [Self::Opened, Self::Wrong, Self::Untried].into_iter().find(|one| one.mark() == mark)
    }
}
