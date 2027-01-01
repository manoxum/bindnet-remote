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
use crate::wire::frames::{LEAVE, Side};

/// Entre empurrar a borda e o nó devolver o arrasto.
const SHOVE: Duration = Duration::from_secs(3);
/// Quanto se tem de ter andado, a arrastar, em direção à porta. O ponteiro verdadeiro do nó é
/// acelerado pelo sistema dele e chega à borda antes do que aqui se conta: exigir que a conta
/// daqui lá chegasse recusava o que o nó apanhava.
const LEAN: f64 = 60.0;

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

    /// Um movimento com o botão premido: `toward`, quanto foi na direção da porta.
    pub(super) fn note_drag(&mut self, dragging: bool, toward: f64, home: bool) {
        if !dragging {
            return;
        }
        if home {
            self.shoved = Some(Instant::now());
        }
        self.leaned.0 = (self.leaned.0 + toward).max(0.0);
        if toward > 0.0 {
            self.leaned.1 = Some(Instant::now());
        }
    }

    /// Outro botão, ou outro nó: o que se andou antes já não conta.
    pub(super) fn unshove(&mut self, fresh: bool) {
        if fresh {
            (self.shoved, self.leaned) = (None, (0.0, None));
        }
    }

    /// Com o botão premido, este utilizador acabou de levar o nó para casa: empurrou a borda, ou
    /// vinha a arrastar na direção dela. Um clique parado não chega.
    pub fn drags_home(&self) -> bool {
        let fresh = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < SHOVE);
        self.away.is_some() && self.holds_primary() && (fresh(self.shoved) || self.leaned.0 >= LEAN && fresh(self.leaned.1))
    }

    /// O monitor daqui cuja borda `side` tem este ponto (ou o mais perto dele). Entre dois encostados
    /// o ponto é dos dois: é o lado que os distingue.
    pub(super) fn screen_at(&self, side: Side, x: f64, y: f64) -> (Cell, Area) {
        let away = |area: &Area| (area.x - x).max(x - area.x - area.width).max(0.0) + (area.y - y).max(y - area.y - area.height).max(0.0);
        let off = |area: &Area| match side {
            Side::Left => (x - area.x).abs(),
            Side::Right => (x - area.x - area.width).abs(),
            Side::Top => (y - area.y).abs(),
            Side::Bottom => (y - area.y - area.height).abs(),
        };
        let screens = self.screens();
        screens
            .into_iter()
            .min_by(|a, b| away(&a.1).total_cmp(&away(&b.1)).then(off(&a.1).total_cmp(&off(&b.1))))
            .unwrap_or((HOME, Area { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }))
    }

    /// O nó onde se ia entrar. Com o ecrã seguro à frente dele o rato fica em casa, em `back`; vindo de
    /// outro nó, `travel` já não chega aqui.
    pub(super) fn enterable<'a>(&mut self, peers: &'a mut BTreeMap<String, Peer>, node: &str, back: (f64, f64)) -> Option<&'a mut Peer> {
        let peer = peers.get_mut(node)?;
        if peer.is_walled() {
            self.release(Some(back), "o nó tem o ecrã seguro à frente (UAC ou bloqueio)");
            return None;
        }
        Some(peer)
    }

    /// O nó entrou aqui: se o rato daqui estava nele, volta. Um não fica preso no outro.
    pub fn yield_to(&mut self, peer: &mut Peer, why: &str) {
        if self.away.as_ref().is_some_and(|away| away.node == peer.node.id) {
            // Sem repor a posição: a entrada dele é que diz onde o ponteiro fica.
            peer.drive(LEAVE, vec![]);
            self.away = None;
            self.release(None, why);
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
