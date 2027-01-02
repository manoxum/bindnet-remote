//! O ajudante do PIN escrito na projeção, e as tentativas que voltam quando a pessoa desbloqueia.
use std::time::{Duration, Instant};

use super::Standing;
use crate::windows::registry::unlock;
use crate::windows::{log, observe, pipe, spawn};

/// Quanto se espera pelo ajudante depois de a sessão abrir: ainda guarda as tentativas e diz como correu.
const FAREWELL: Duration = Duration::from_secs(4);

pub struct Unlocking {
    helper: Standing,
    locked: Option<Instant>,
    /// Já se repuseram desde que esta sessão abriu.
    restored: Option<u32>,
}

impl Unlocking {
    pub fn new() -> Self {
        Self { helper: Standing::new("unlock", spawn::SECURE), locked: None, restored: None }
    }

    pub fn tend(&mut self, session: u32) {
        let anyone = !unlock::unlockers().is_empty();
        let locked = anyone && observe::locked(session);
        if locked {
            (self.locked, self.restored) = (Some(Instant::now()), None);
        }
        let wanted = anyone && self.locked.is_some_and(|at| at.elapsed() < FAREWELL);
        self.helper.tend(session, wanted, || locked && pipe::signed_in(session));
        // Só com o Windows a dizer que está desbloqueada, e depois de o ajudante acabar.
        if anyone && !wanted && self.restored != Some(session) && observe::unlocked(session) {
            self.restored = Some(session);
            if let Err(problem) = unlock::change(bindnet_uac::lock::Attempts::unlocked) {
                log::once(&format!("desbloquear: não se repuseram as tentativas: {problem}"));
            }
        }
    }

    pub fn stop(self) {
        self.helper.stop();
    }
}
