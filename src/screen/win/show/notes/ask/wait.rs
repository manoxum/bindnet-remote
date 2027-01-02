//! Da imagem à vista até se poder responder: «Responder», a espera, e o que a faz recomeçar.
use std::time::Instant;

use bindnet_uac::view::Reply;

use super::{Ask, Phase};

impl Ask {
    /// Esta imagem está no monitor, inteira. `false`: já se sabia, ou é outra.
    pub fn painted(&mut self, id: usize, now: Instant) -> bool {
        if self.painted.is_some() || self.cramped || self.shot.as_ref().is_none_or(|shot| shot.id != id) {
            return false;
        }
        self.painted = Some(now);
        self.still.seen(now);
        if std::mem::take(&mut self.due) {
            self.phase = Phase::Armed;
        }
        true
    }

    /// O que falta dizer ao ajudante: «vi esta imagem», uma só vez por imagem.
    pub fn shown(&mut self) -> Option<Reply> {
        let shot = self.shot.as_ref().filter(|_| self.painted.is_some() && !self.told)?;
        self.told = true;
        Some(Reply::Shown(shot.number))
    }

    /// Outra coisa tapou o pedido, ou ele deixou de caber: o que se veja depois volta a pedir «Responder».
    pub fn hidden(&mut self) {
        (self.phase, self.painted, self.touched) = (Phase::Seen, None, None);
        (self.restart, self.due, self.moving) = (false, false, false);
        self.still.forget();
        self.keys.iter_mut().for_each(|held| held.counts = false);
    }

    pub fn size(&self) -> Option<(i32, i32)> {
        self.shot.as_ref().map(|shot| shot.size)
    }

    /// Se a imagem cabe na doca sem ficar ilegível.
    pub fn fits(&mut self, fits: bool) {
        if !fits && !self.cramped {
            self.hidden();
        }
        self.cramped = !fits;
    }

    /// «Responder».
    pub fn arm(&mut self) -> Option<Reply> {
        let shot = self.shot.as_ref().filter(|_| self.phase == Phase::Seen && self.painted.is_some())?;
        (self.phase, self.again, self.moving) = (Phase::Arming, false, false);
        Some(Reply::Arm(shot.number))
    }

    pub fn arming(&self) -> bool {
        self.phase == Phase::Arming
    }

    /// A espera conta-se de novo a partir de agora: a imagem mudou de tamanho e acabou de se ver.
    pub fn restarts(&mut self) -> bool {
        self.painted.is_some() && std::mem::take(&mut self.restart)
    }

    /// Passou a espera. Com uma imagem nova por mostrar, fica para quando se vir.
    pub fn armed(&mut self) {
        if self.arming() && !self.restart {
            self.due = self.painted.is_none();
            if !self.due {
                self.phase = Phase::Armed;
            }
        }
    }
}
