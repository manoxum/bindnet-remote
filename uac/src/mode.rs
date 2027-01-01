//! Para que serve uma sessão. Autorizam-se à parte, e o que se assina para uma não serve na outra.
use std::time::Duration;

use crate::{Desktop, Gesture};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Um UAC no ecrã seguro: rato e três teclas.
    Prompt,
    /// Janelas de administrador na secretária da pessoa: rato e teclado inteiro.
    Window,
    /// O ecrã de bloqueio: rato e teclado inteiro, para escrever o PIN ou a senha.
    Lock,
}

impl Mode {
    /// O modo de um desafio, pelo primeiro byte.
    pub fn of(challenge: &[u8]) -> Option<Self> {
        [Self::Prompt, Self::Window, Self::Lock].into_iter().find(|mode| challenge.first() == Some(&mode.mark()))
    }

    pub(crate) fn mark(self) -> u8 {
        match self {
            Self::Prompt => 1,
            Self::Window => 3,
            // A 2 é a dos gestos (`GESTURE`).
            Self::Lock => 4,
        }
    }

    pub(crate) fn domain(self) -> &'static str {
        match self {
            Self::Prompt => "gesture",
            Self::Window => "window",
            Self::Lock => "lock",
        }
    }

    /// O UAC desiste aos dois minutos; a uma janela de administrador e ao bloqueio dá-se outra
    /// sessão a seguir.
    pub fn life(self) -> Duration {
        Duration::from_secs(if self == Self::Prompt { 120 } else { 3600 })
    }

    /// Logo no início nada se carrega: um clique que já vinha a caminho não conta.
    pub fn grace(self) -> Duration {
        Duration::from_millis(if self == Self::Prompt { 800 } else { 200 })
    }

    pub(crate) fn takes(self, gesture: &Gesture) -> bool {
        match gesture {
            Gesture::Key(..) => self == Self::Prompt,
            Gesture::Scan(..) | Gesture::Hold => self != Self::Prompt,
            Gesture::Move(..) | Gesture::Button(..) | Gesture::Wheel(..) => true,
        }
    }

    pub fn may_inject(self, desktop: Desktop) -> bool {
        match self {
            Self::Prompt => desktop.secure && desktop.consent && desktop.unlocked,
            Self::Window => desktop.ordinary && desktop.unlocked,
            // A mesma secretária do UAC: só com o bloqueio confirmado e sem nenhum pedido de autorização.
            Self::Lock => desktop.secure && desktop.locked && !desktop.consent,
        }
    }
}
