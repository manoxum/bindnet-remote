//! Onde se largou a referência que veio de outro computador.
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    /// A pasta apontada; `None`: as Transferências.
    Folder(Option<PathBuf>),
    /// Em cima de uma aplicação: guarda-se nas Transferências e arrasta-se de lá para ela.
    App(Aim),
}

impl Default for Spot {
    fn default() -> Spot {
        Spot::Folder(None)
    }
}

impl Spot {
    /// `local`: o botão que a largou é o deste computador.
    pub fn taken_by(self, local: bool) -> Spot {
        match self {
            Spot::App(aim) => Spot::App(Aim { local, ..aim }),
            folder => folder,
        }
    }
}

/// A janela em que se largou e quando: só se arrasta para ela enquanto for a mesma, com o ponteiro
/// ainda no sítio.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    /// A janela, como o sistema a identifica.
    pub window: u64,
    /// Onde o ponteiro estava (só o Windows o diz; no GNOME guarda-o a extensão).
    pub x: i32,
    pub y: i32,
    pub since: Instant,
    pub local: bool,
    /// Era a janela que mostra outro computador: o nome dele. O que lá se larga é para ele.
    pub shows: Option<String>,
}

impl Aim {
    /// O computador que a janela com este título mostra; `None`: é uma aplicação qualquer.
    #[cfg(any(windows, target_os = "linux", test))]
    pub fn shown_by(title: &str) -> Option<String> {
        title.strip_prefix(crate::appwindow::protocol::VIEWER_MARK).map(str::to_string)
    }
}
