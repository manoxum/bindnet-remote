//! Quando o ajudante pode mexer: só num UAC no ecrã seguro. O bloqueio e o início de sessão
//! usam a mesma secretária e ficam de fora.

/// O que o ajudante observa no Windows antes de cada gesto. Na dúvida, `false` em `unlocked`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Desktop {
    /// A secretária que recebe os gestos é a «Winlogon».
    pub secure: bool,
    /// Há um `consent.exe` de `System32`, desta sessão, a correr como SYSTEM.
    pub consent: bool,
    /// A sessão está de certeza desbloqueada.
    pub unlocked: bool,
}

pub fn may_inject(desktop: Desktop) -> bool {
    desktop.secure && desktop.consent && desktop.unlocked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unlocked_uac_prompt() {
        for bits in 0..8 {
            let desktop = Desktop { secure: bits & 1 != 0, consent: bits & 2 != 0, unlocked: bits & 4 != 0 };
            assert_eq!(may_inject(desktop), bits == 7);
        }
    }
}
