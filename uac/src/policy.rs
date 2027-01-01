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

/// O que o Windows diz de como pede autorização nesta sessão. `None`: não se conseguiu ler.
#[derive(Clone, Copy, Debug)]
pub struct Asking {
    /// A pessoa é administradora com o acesso reduzido: confirma, em vez de escrever a senha de outro.
    pub reduced: Option<bool>,
    /// Há na sessão programas de outra pessoa. O Windows não diz quem fez cada pedido, e a essa pedia a senha.
    pub others: Option<bool>,
    /// `ConsentPromptBehaviorAdmin`. Em falta conta como dúvida.
    pub behavior: Option<u32>,
    /// `TypeOfAdminApprovalMode`. Em falta conta como dúvida. O 2 é a proteção de administrador, que pede sempre o PIN ou a senha.
    pub kind: Option<u32>,
}

impl Asking {
    /// O pedido só tem «Sim» e «Não». Na dúvida conta como pedindo senha, e desses nunca vai imagem: o ritmo dela
    /// dizia quantas teclas se escreveram.
    pub fn only_confirms(self) -> bool {
        self.reduced == Some(true) && self.others == Some(false) && matches!(self.behavior, Some(2 | 4 | 5)) && matches!(self.kind, Some(0 | 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;

    #[test]
    fn in_doubt_it_asks_for_a_password() {
        let usual = Asking { reduced: Some(true), others: Some(false), behavior: Some(5), kind: Some(1) };
        assert!(usual.only_confirms());
        for other in [
            Asking { reduced: Some(false), ..usual },
            Asking { reduced: None, ..usual },
            Asking { others: Some(true), ..usual },
            Asking { others: None, ..usual },
            Asking { behavior: None, ..usual },
            Asking { behavior: Some(1), ..usual },
            Asking { behavior: Some(3), ..usual },
            Asking { kind: Some(2), ..usual },
            Asking { kind: None, ..usual },
        ] {
            assert!(!other.only_confirms(), "{other:?}");
        }
    }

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
