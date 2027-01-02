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
    /// A janela ainda tem a largura ou a altura do ecrã: nasce assim, antes de se desenhar.
    pub covers: bool,
    /// Corre nesta sessão o ecrã do Windows do Ctrl+Alt+Del e do bloqueio, ou não se conseguiu saber.
    pub menu: bool,
}

/// Uma janela tão larga ou tão alta como o monitor. Não chega comparar as duas medidas juntas: o pedido nasce com a
/// largura toda e sem a altura da barra, e a imagem dele era quase o ecrã inteiro.
pub fn covers((width, height): (i32, i32), (wide, high): (i32, i32)) -> bool {
    width >= wide || height >= high
}

impl Watch {
    /// O pedido que está à frente, se não houver nenhuma dúvida.
    pub fn prompt(&self) -> Option<Prompt> {
        self.focus.filter(|_| Mode::Prompt.may_inject(self.desktop) && !self.covers && !self.menu)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_as_wide_or_as_tall_as_the_screen_is_not_the_prompt() {
        let screen = (1920, 1080);
        for size in [(1920, 1080), (1920, 1032), (456, 1080), (1936, 400)] {
            assert!(covers(size, screen), "{size:?}");
        }
        assert!(!covers((456, 376), screen));
        assert!(!covers((1919, 1079), screen));
    }

    #[test]
    fn neither_a_covering_window_nor_the_windows_menu_gives_a_prompt() {
        let one = Prompt { process: 7, born: 1, window: 9 };
        let desktop = Desktop { secure: true, consent: true, unlocked: true, ..Desktop::default() };
        let usual = Watch { desktop, focus: Some(one), covers: false, menu: false };
        assert_eq!(usual.prompt(), Some(one));
        assert_eq!(Watch { covers: true, ..usual }.prompt(), None);
        assert_eq!(Watch { menu: true, ..usual }.prompt(), None);
    }
}
