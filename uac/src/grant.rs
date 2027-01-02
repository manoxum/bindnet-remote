//! O que a pessoa escolheu na janela de administrador. Vai num só byte: do processo elevado ao agente, e de um agente ao outro
//! para se mostrar. Quem decide é o que está em HKLM.

const VIEW: u8 = 1;
const UNLOCK: u8 = 2;
const FAR: u8 = 4;
const STOPPED: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grant {
    /// Ver e responder aos UAC na projeção.
    pub view: bool,
    /// E também pela internet. O PIN é sempre só na rede local.
    pub far: bool,
    /// Desbloquear com o PIN.
    pub unlock: bool,
    /// Já houve tantos PIN errados que só se volta a permitir à frente do computador.
    pub stopped: bool,
}

impl Grant {
    pub fn any(self) -> bool {
        self.view || self.unlock
    }

    pub fn byte(self) -> u8 {
        let one = |on: bool, bit: u8| if on { bit } else { 0 };
        one(self.view, VIEW) | one(self.far, FAR) | one(self.unlock, UNLOCK) | one(self.stopped, STOPPED)
    }

    /// `None`: não é nada que se conheça.
    pub fn read(byte: u8) -> Option<Self> {
        let has = |bit: u8| byte & bit != 0;
        let grant = Self { view: has(VIEW), far: has(FAR), unlock: has(UNLOCK), stopped: has(STOPPED) };
        (grant.byte() == byte && (grant.view || !grant.far) && (grant.unlock || !grant.stopped)).then_some(grant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_makes_sense_is_read() {
        let good: Vec<u8> = (0..=u8::MAX).filter(|byte| Grant::read(*byte).is_some()).collect();
        assert_eq!(good, [0, 1, 2, 3, 5, 7, 10, 11, 15]);
        assert!(good.iter().all(|byte| Grant::read(*byte).unwrap().byte() == *byte));
        assert!(!Grant::read(0).unwrap().any());
    }
}
