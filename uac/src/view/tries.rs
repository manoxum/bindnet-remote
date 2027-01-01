//! As vezes que o Windows já começou a ligar alguém. Guardam-se em disco: cada tentativa pode ser um processo
//! novo, e só em memória o limite recomeçava com ele.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::Refused;

const TRIES: u32 = 3;
const WAIT: u64 = 60;
pub const TRIES_SIZE: usize = 4 + 8;

/// Ao fim de três, espera-se um minuto. Usa a hora do sistema, que vale entre processos e que só um
/// administrador muda.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tries {
    used: u32,
    /// Segundos desde 1970.
    last: u64,
}

impl Tries {
    /// O que ficou guardado onde só SYSTEM e administradores escrevem; `None` se nunca se guardou. Estragado
    /// conta como esgotado agora: não pode servir para recomeçar.
    pub fn load(stored: Option<&[u8]>, now: SystemTime) -> Self {
        let Some(stored) = stored else { return Self::default() };
        let read = || Some(Self { used: u32::from_be_bytes(stored.get(..4)?.try_into().ok()?), last: u64::from_be_bytes(stored.get(4..)?.try_into().ok()?) });
        read().unwrap_or(Self { used: TRIES, last: seconds(now) })
    }

    pub fn bytes(&self) -> [u8; TRIES_SIZE] {
        let mut all = [0; TRIES_SIZE];
        all[..4].copy_from_slice(&self.used.to_be_bytes());
        all[4..].copy_from_slice(&self.last.to_be_bytes());
        all
    }

    pub(super) fn take(&mut self, now: SystemTime) -> Result<(), Refused> {
        let now = seconds(now);
        if self.used >= TRIES {
            // O relógio andou para trás: espera-se um minuto a contar de agora, e não até lá chegar.
            self.last = self.last.min(now);
            if now - self.last < WAIT {
                return Err(Refused::TooSoon);
            }
            self.used = 0;
        }
        (self.used, self.last) = (self.used + 1, now);
        Ok(())
    }
}

fn seconds(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs()
}
