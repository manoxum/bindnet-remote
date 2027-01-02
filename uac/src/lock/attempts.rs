//! Quantos PIN se aceitam de longe enquanto o Windows está bloqueado. Abaixo do travão do próprio Windows, para que errar
//! de longe não tranque o PIN a quem está ao pé dele.
use crate::Refused;

/// Por bloqueio, entre todos os que podem desbloquear.
pub const LIMIT: u8 = 3;

/// De um só bloqueio; no seguinte começa outra. Guarda-a o serviço, e não o ajudante: relançá-lo não dá mais tentativas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attempts(u8);

impl Attempts {
    /// As já gastas neste bloqueio. Um número impossível vale por todas.
    pub fn after(used: u8) -> Self {
        Self(used.min(LIMIT))
    }

    pub fn used(self) -> u8 {
        self.0
    }

    /// O número da próxima, a contar de 1.
    pub(super) fn next(self) -> Result<u8, Refused> {
        if self.0 < LIMIT { Ok(self.0 + 1) } else { Err(Refused::Closed) }
    }

    /// Gasta a tentativa `number`, e nenhuma outra: duas ofertas abertas não valem duas vezes o mesmo número.
    pub(super) fn spend(&mut self, number: u8) -> Result<(), Refused> {
        if self.next()? != number {
            return Err(Refused::Repeated);
        }
        self.0 = number;
        Ok(())
    }
}
