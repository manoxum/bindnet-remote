//! O caminho para casa: os monitores daqui e o arrasto que de um nó se empurrou para cá.
use std::collections::BTreeMap;
use std::time::Duration;

use tokio::time::Instant;

use super::Pilot;
use crate::hub::Peer;
use crate::input::Grab;
use crate::input::edge::Area;
use crate::input::grid::{Cell, HOME};
use crate::input::keys;
use crate::wire::frames::LEAVE;

/// Entre empurrar a borda e o nó devolver o arrasto.
const SHOVE: Duration = Duration::from_secs(3);

impl Pilot {
    /// O botão principal que este utilizador tem premido no nó.
    pub(super) fn holds_primary(&self) -> bool {
        self.held.contains(&[keys::LEFT_BUTTON, keys::LEFT_BUTTON + 1])
    }

    /// O botão premido em casa com que se voltou ao nó: passa a contar como premido lá.
    pub fn adopt_button(&mut self) {
        self.adopted = true;
        self.held.set(keys::LEFT_BUTTON, true);
    }

    /// Com os botões trocados larga-se o direito, que também é o principal.
    pub(super) fn press(&mut self, code: u16, down: bool) {
        self.held.set(code, down);
        if !down && (code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1) && std::mem::take(&mut self.adopted) {
            self.held.set(keys::LEFT_BUTTON, false);
        }
    }

    pub fn carries_back(&self) -> bool {
        self.adopted && self.away.is_some() && self.holds_primary()
    }

    pub(super) fn note_shove(&mut self, home: bool) {
        if home {
            self.shoved = Some(Instant::now());
        }
    }

    /// Com o botão premido, este utilizador acabou de empurrar o nó para casa.
    pub fn drags_home(&self) -> bool {
        self.away.is_some() && self.holds_primary() && self.shoved.is_some_and(|at| at.elapsed() < SHOVE)
    }

    /// O monitor daqui onde está o ponto (ou o mais perto dele).
    pub(super) fn screen_at(&self, x: f64, y: f64) -> (Cell, Area) {
        let away = |area: &Area| (area.x - x).max(x - area.x - area.width).max(0.0) + (area.y - y).max(y - area.y - area.height).max(0.0);
        let screens = self.screens();
        screens.into_iter().min_by(|a, b| away(&a.1).total_cmp(&away(&b.1))).unwrap_or((HOME, Area { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }))
    }

    /// O nó entrou aqui: se o rato daqui estava nele, volta. Um não fica preso no outro.
    pub fn yield_to(&mut self, peer: &mut Peer) {
        if self.away.as_ref().is_some_and(|away| away.node == peer.node.id) {
            // Sem repor a posição: a entrada dele é que diz onde o ponteiro fica.
            peer.drive(LEAVE, vec![]);
            self.away = None;
            self.release(None, "o nó entrou aqui ou mandou o rato para casa");
        }
    }

    /// O nó deixou de estar disponível: o rato volta a este computador.
    pub fn forget(&mut self, node: &str) {
        if self.away.as_ref().is_some_and(|away| away.node == node)
            && let Some(away) = self.away.take()
        {
            self.release(Some(away.from), "ligação perdida ou nó retirado");
        }
    }

    /// Volta já a este computador, para onde se tinha saído.
    pub fn abort(&mut self, peers: &mut BTreeMap<String, Peer>) {
        if let Some(peer) = self.target().and_then(|node| peers.get_mut(&node)) {
            self.come_home(peer, None, "um arrasto para largar na borda");
        }
    }

    /// «Desfazer espelho»: volta a casa e, mesmo sem se julgar fora, larga a captura.
    pub fn let_go_all(&mut self, peers: &mut BTreeMap<String, Peer>) {
        match self.target().and_then(|node| peers.get_mut(&node)) {
            Some(peer) => self.come_home(peer, None, "desfazer espelho"),
            None => self.release(None, "desfazer espelho"),
        }
    }

    pub(super) fn release(&mut self, at: Option<(f64, f64)>, why: &str) {
        eprintln!("rato volta: {why}");
        self.held.release();
        let _ = self.grab.send(Grab::Release(at));
        self.tell_suspended();
        self.announce();
    }
}
