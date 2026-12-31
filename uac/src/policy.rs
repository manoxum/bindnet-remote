//! Quando o ajudante pode mexer. O bloqueio e o início de sessão usam a mesma secretária que o UAC e
//! ficam sempre de fora.

/// O que o ajudante observa no Windows antes de cada gesto. Na dúvida, `false`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Desktop {
    /// A secretária que recebe os gestos é a «Winlogon».
    pub secure: bool,
    /// Essa secretária é a da pessoa («Default»).
    pub ordinary: bool,
    /// Há um `consent.exe` de `System32`, desta sessão, a correr como SYSTEM.
    pub consent: bool,
    /// A sessão está de certeza desbloqueada.
    pub unlocked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;

    #[test]
    fn each_mode_only_on_its_own_unlocked_desktop() {
        for bits in 0..16 {
            let desktop = Desktop { secure: bits & 1 != 0, consent: bits & 2 != 0, unlocked: bits & 4 != 0, ordinary: bits & 8 != 0 };
            assert_eq!(Mode::Prompt.may_inject(desktop), bits & 7 == 7);
            assert_eq!(Mode::Window.may_inject(desktop), bits & 12 == 12);
        }
    }
}
