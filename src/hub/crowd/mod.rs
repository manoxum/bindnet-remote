//! Várias pessoas no mesmo computador: quem cá está, quem pode entrar e por onde passa cada gesto
//! até ao rato e ao teclado, que são um só.
mod admission;
mod arbiter;
#[cfg(all(test, target_os = "linux"))]
mod bench;
mod colors;
mod owner;
mod stuck;
pub(super) use stuck::CONFIRM_EVERY;
mod tell;
#[cfg(test)]
mod tests;
mod turn;
mod waiting;

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use super::Hub;
use super::screens::fence::{self, Fenced};
use crate::input::Watching;
use crate::wire::frames::{BUTTON, ENTER, HELD, KEY, SCROLL, TEXT};
use arbiter::Arbiter;
use colors::Colors;

/// Com gestos à espera da vez, de quanto em quanto tempo se volta a ver se já é a deles.
const RETRY: Duration = Duration::from_millis(10);
/// Os cursores dos outros não precisam de ir mais depressa do que o ecrã os desenha.
const CURSORS_EVERY: Duration = Duration::from_millis(8);
/// O mesmo aviso não se repete a cada tecla.
const WARN_EVERY: Duration = Duration::from_millis(1500);

pub(super) struct Room {
    arbiter: Arbiter,
    colors: Colors,
    /// 0 = sem limite.
    pub max: usize,
    /// Há mais do que um a controlar: só então se procura saber da pessoa sentada.
    shared: watch::Sender<Watching>,
    /// A última lista que cada um recebeu.
    told: BTreeMap<String, Vec<u8>>,
    warned: BTreeMap<String, Instant>,
    tried: Instant,
    cursors: Vec<u8>,
    cursors_at: Instant,
    pub moved: bool,
    pub fenced: Fenced,
    pub(super) stuck: stuck::Stuck,
}

impl Room {
    pub fn new(shared: watch::Sender<Watching>) -> Room {
        let (arbiter, colors, now) = (Arbiter::default(), Colors::default(), Instant::now());
        let (told, warned, stuck) = Default::default();
        Room { arbiter, colors, max: 0, shared, told, warned, tried: now, cursors: vec![], cursors_at: now, moved: false, fenced: None, stuck }
    }

    /// Quando é preciso voltar aqui sem que aconteça mais nada.
    pub fn due(&self) -> Option<Instant> {
        let retry = self.arbiter.waiting().then(|| self.tried + RETRY);
        let draw = self.moved.then(|| self.cursors_at + CURSORS_EVERY);
        retry.into_iter().chain(draw).min()
    }

    /// Volta a contar tudo a este nó.
    pub fn forget(&mut self, node: &str) {
        self.told.remove(node);
        self.cursors.clear();
    }

    pub fn color(&self, node: &str) -> &'static str {
        self.colors.of(node)
    }

    pub fn acting(&self, node: &str) -> bool {
        self.arbiter.acting(node, Instant::now())
    }
}

impl Hub {
    /// Um gesto de outro nó, já com o acordo confirmado.
    pub(super) fn gesture(&mut self, node: &str, kind: u8, data: &[u8]) {
        let (admitted, now) = (self.admits(node), Instant::now());
        let Some(peer) = self.peers.get_mut(node) else { return };
        if !(peer.node.drives_me() || peer.lent) || !admitted {
            let why = if peer.node.drives_me() { self.full() } else { "Este computador só o deixa ver.".into() };
            // Passar o rato por cima da imagem não é tentar mexer.
            if matches!(kind, BUTTON | KEY | SCROLL | TEXT) {
                self.warn(node, why);
            }
            return;
        }
        if owner::still_home(peer, kind, now) {
            return;
        }
        peer.sent_home = None;
        fence::follow(&mut self.room.fenced, peer, (kind, data), &self.monitors, &self.projected);
        // Mudar de canal não é um gesto.
        if kind == ENTER {
            self.pilot.yield_to(peer, "o rato desse nó entrou aqui");
        }
        if kind != HELD {
            peer.last_gesture = Some(now);
            peer.links.used();
            self.pilot.suspend(true);
        }
        let draws = owner::draws(peer, kind);
        for act in peer.held.read(kind, data) {
            self.room.arbiter.act(node, draws, act, now);
        }
        self.room.moved = true;
        self.settle_room();
    }

    /// Passa ao sistema o que já se pode fazer e conta aos outros o que mudou.
    pub(super) fn settle_room(&mut self) {
        let now = Instant::now();
        if self.room.arbiter.waiting() && now >= self.room.tried + RETRY {
            self.room.tried = now;
            self.room.arbiter.tick(now);
        }
        for act in self.room.arbiter.done.drain(..) {
            let _ = self.acts.send(act);
        }
        for (node, refusal) in std::mem::take(&mut self.room.arbiter.refused) {
            let why = self.explain(&refusal);
            self.warn(&node, why);
        }
        let shared = self.watching(now);
        if self.room.shared.send_if_modified(|before| std::mem::replace(before, shared) != shared) {
            self.tell_room();
        }
        self.draw_cursors(now);
    }

    /// Quem está sentado ao computador mexeu nele.
    pub(super) fn person_here(&mut self) {
        crate::input::edge::fence::lost();
        if self.send_home() {
            return self.tell_room();
        }
        self.room.arbiter.person(Instant::now());
        self.settle_room();
        self.tell_room();
    }
}
