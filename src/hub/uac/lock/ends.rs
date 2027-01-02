//! O que a janela de quem controla pode fazer agora, e como a conversa acaba quando ninguém responde.
use std::time::{Duration, Instant};

use bindnet_uac::lock::{REPLY_LIFE, Request};

use super::Bolt;
use super::mine::Step;
use crate::hub::Peer;
use crate::hub::uac::{Scope, keys};
use crate::link::Session;
use crate::wire::bolt::Told;
use crate::wire::frames::{UNLOCK_ASK, UNLOCK_PIN, UNLOCK_SEEN};
use crate::wire::messages::Abilities;

/// Sem oferta até aqui, não respondeu. Menos do que ela dura: a que chegasse depois já não servia.
const OFFERS: Duration = Duration::from_secs(8);

impl Peer {
    /// A janela daqui sabe desbloquear, e o outro aceita que se tente. Parado ou só a ver, não.
    pub(in crate::hub) fn may_unlock(&self) -> bool {
        Abilities::MINE.unlocks
            && self.greeting.as_ref().is_some_and(|greeting| greeting.can.unlocks)
            && self.node.is_mine_to_control()
            && self.shows_prompts()
            && self.takes(UNLOCK_ASK)
            && !self.gated()
    }

    /// Por agora só na mesma rede.
    pub(super) fn reaches(&self) -> bool {
        #[cfg(test)]
        if super::NEAR.get() {
            return true;
        }
        Scope::Local.reaches(self.links.of(Session::Control).as_deref())
    }

    pub(in crate::hub) fn unlock_tells(&self, told: &Told) {
        if self.shows_prompts()
            && let Some((_, window)) = &self.window
        {
            window.send(UNLOCK_SEEN, &told.write());
        }
    }

    pub(super) fn ask_offer(&mut self, dir: &std::path::Path, again: bool) {
        let linked = keys::pinned(dir, &self.node.id).is_some() && keys::word(dir, &self.node.id).is_some();
        let request = Request::new(Instant::now());
        self.bolt.0 = match request {
            _ if !self.reaches() => return self.unlock_tells(&Told::Far),
            _ if !linked => return self.unlock_tells(&Told::Unlinked),
            None => return self.unlock_tells(&Told::Silent),
            Some(request) => {
                self.links.send(UNLOCK_PIN, request.message().to_vec());
                Step::Asking(request, Instant::now(), again)
            }
        };
    }

    /// Várias vezes por segundo: o que ficou sem resposta, ou sem janela.
    pub(in crate::hub) fn bolt_tick(&mut self) {
        let late = match &self.bolt.0 {
            Step::Idle | Step::Typing if self.may_unlock() => return,
            Step::Idle => return,
            Step::Asking(_, since, _) | Step::Sending(_, since, _) => since.elapsed() >= OFFERS,
            Step::Sent(_, since) => since.elapsed() >= REPLY_LIFE,
            Step::Typing => false,
        };
        if late || !self.may_unlock() {
            self.bolt_gone();
        }
    }

    /// Acabou a conversa: caiu a ligação, fechou-se a janela ou passou o tempo.
    pub(in crate::hub) fn bolt_gone(&mut self) {
        match std::mem::take(&mut self.bolt.0) {
            Step::Idle => {}
            Step::Sent(..) => self.unlock_tells(&Told::Unknown),
            // O PIN anterior saiu daqui; só não se soube quantas restam.
            Step::Asking(.., true) => self.unlock_tells(&Told::Untried(0)),
            _ => self.unlock_tells(&Told::Silent),
        }
    }
}

#[cfg(test)]
impl Bolt {
    /// Como se tivesse passado este tempo.
    pub fn aged(&mut self, time: Duration) {
        if let Step::Asking(_, since, _) | Step::Sending(_, since, _) | Step::Sent(_, since) = &mut self.0 {
            *since = since.checked_sub(time).unwrap();
        }
    }
}
