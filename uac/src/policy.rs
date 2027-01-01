//! Quando o ajudante pode mexer. O bloqueio usa a mesma secretária que o UAC e só abre a quem foi
//! autorizado para ele à parte (`Mode::Lock`). Sem sessão aberta (início de sessão) não há canal.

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
    /// A sessão está de certeza bloqueada.
    pub locked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;

    #[test]
    fn each_mode_only_on_its_own_desktop() {
        for bits in 0..32u8 {
            let on = |bit: u8| bits & bit != 0;
            let desktop = Desktop { secure: on(1), consent: on(2), unlocked: on(4), ordinary: on(8), locked: on(16) };
            assert_eq!(Mode::Prompt.may_inject(desktop), bits & 7 == 7);
            assert_eq!(Mode::Window.may_inject(desktop), bits & 12 == 12);
            assert_eq!(Mode::Lock.may_inject(desktop), on(1) && on(16) && !on(2));
        }
    }
}
