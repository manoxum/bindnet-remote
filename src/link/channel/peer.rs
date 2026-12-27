//! O que se sabe do outro lado de um canal, e o que isso permite.
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::Link;
use crate::wire::messages::Abilities;
use crate::wire::pacts::{NEW, Pact};

/// Quanto tempo se usa o mesmo segredo de uma ligação. As chaves mudam a cada hora sem parar (ver
/// wire/sealed), mas todas derivam dele: abrir outra ao lado troca-o com um X25519 novo.
const WORN_AFTER: Duration = Duration::from_secs(3600);

impl Link {
    /// Chegou a apresentação do outro lado.
    pub fn introduced(&self, hello: &[u8], pact: &Pact) {
        let can = Abilities::of(hello);
        pact.heard(can.handshake);
        self.outgrown.store(self.is_old() && can.handshake >= NEW, Ordering::Relaxed);
        self.pieces.store(can.pieces, Ordering::Relaxed);
        self.resumes.store(can.resumes, Ordering::Relaxed);
        if can.parks && self.medium.kind == "bluetooth" {
            self.health.may_park();
        }
    }

    /// Com um meio mais rápido a responder, o Bluetooth fica de reserva, calado. Sem ele, mede-se já:
    /// é por aqui que o controle pode ter de seguir.
    pub fn park(&self, on: bool) {
        if self.health.park(on) {
            self.ask();
        }
    }

    pub fn spoke_old(&self, old: bool) {
        self.old.store(old, Ordering::Relaxed);
    }

    pub(in crate::link) fn is_old(&self) -> bool {
        self.old.load(Ordering::Relaxed)
    }

    /// Abriu com a versão 1 e os dois sabem a 2: abre-se outro, e só então este sai.
    pub fn outgrown(&self) -> bool {
        self.outgrown.load(Ordering::Relaxed)
    }

    /// Foi ligado daqui há mais de uma hora.
    pub fn worn(&self) -> bool {
        self.dialed && self.since.elapsed() > WORN_AFTER
    }

    pub(in crate::link) fn resumes(&self) -> bool {
        self.resumes.load(Ordering::Relaxed)
    }

    pub(in crate::link) fn counts(&self) {
        self.counted.store(true, Ordering::Relaxed);
    }

    pub(in crate::link) fn is_counted(&self) -> bool {
        self.counted.load(Ordering::Relaxed)
    }

    pub fn through_hotspot(&self, on: bool) {
        self.hotspot.store(on, Ordering::Relaxed);
    }

    pub fn is_hotspot(&self) -> bool {
        self.hotspot.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Medium, Set};
    use crate::wire::conn::Secret;

    /// O canal que abriu na versão antiga sai quando entra o da nova, e nunca o contrário, seja quem for
    /// que ligou.
    #[tokio::test]
    async fn a_newer_handshake_takes_the_place_of_the_old_one() {
        let pact = Pact::of(&Secret { id: [80; 16], key: [1; 32], issuer: true });
        let link = |old, dialed| {
            let link = Link::new(Medium { kind: "network", name: "rede".into() }, "a|b".into(), "b".into(), dialed);
            link.spoke_old(old);
            link
        };
        let set = Set::new(true);
        let old = link(true, true);
        old.introduced(br#"{"name":"antigo"}"#, &pact);
        assert!(set.add(old.clone()) && !old.outgrown(), "com um nó antigo fica");
        old.introduced(br#"{"handshake":2}"#, &pact);
        assert!(old.outgrown() && old.alive(), "não se larga antes de haver outro");
        let new = link(false, false);
        assert!(set.add(new.clone()));
        assert!(!old.alive() && new.alive());
        assert!(!set.add(link(true, true)) && new.alive());
    }
}
