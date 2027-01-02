//! Quantos PIN se aceitam de longe. Abaixo do travão do próprio Windows, para que errar de longe não tranque o PIN a quem
//! está ao pé dele.
use crate::Refused;

/// Por bloqueio, entre todos os que podem desbloquear.
pub const LIMIT: u8 = 3;
/// Seguidas, por muitos bloqueios que haja pelo meio: voltar a bloquear não dá mais.
pub const STREAK: u8 = 6;
pub const ATTEMPTS_SIZE: usize = 2;

/// As já gastas, neste bloqueio e seguidas. Guarda-as o serviço em HKLM, e não o ajudante: relançá-lo ou reiniciar não dá
/// mais tentativas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attempts {
    lock: u8,
    streak: u8,
}

impl Attempts {
    /// O que se guardou. O que não se perceber vale por todas gastas.
    pub fn read(stored: &[u8]) -> Self {
        match *stored {
            [lock, streak] if lock <= LIMIT && lock <= streak && streak <= STREAK => Self { lock, streak },
            _ => Self { lock: LIMIT, streak: STREAK },
        }
    }

    pub fn bytes(self) -> [u8; ATTEMPTS_SIZE] {
        [self.lock, self.streak]
    }

    /// Outro bloqueio, sem se saber ao certo se alguém desbloqueou pelo meio: as seguidas continuam. Sabendo-se, é `unlocked`.
    pub fn locked(&mut self) {
        self.lock = 0;
    }

    /// Abriu, de longe ou à frente do computador: começa tudo de novo. Só com a sessão desbloqueada com certeza.
    pub fn unlocked(&mut self) {
        *self = Self::default();
    }

    /// Quantas restam.
    pub fn left(self) -> u8 {
        (LIMIT - self.lock).min(STREAK - self.streak)
    }

    /// Gasta a tentativa de quando restavam `left`, e nenhuma outra: duas ofertas abertas não valem duas vezes a mesma.
    pub(super) fn spend(&mut self, left: u8) -> Result<(), Refused> {
        match self.left() {
            0 => return Err(Refused::Closed),
            now if now != left => return Err(Refused::Repeated),
            _ => {}
        }
        (self.lock, self.streak) = (self.lock + 1, self.streak + 1);
        Ok(())
    }
}
