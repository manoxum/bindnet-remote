//! Uma janela largada no monitor que mostra um nó («Projetar neste monitor»): entra nesse nó, como se
//! tivesse passado pela porta dele. Num monitor só daqui não se faz nada: quem a muda é o sistema.
use super::drag::SEEN_THERE;
use crate::appwindow::drag::Dragger;
use crate::appwindow::log::note;
use crate::hub::Hub;
use crate::input::edge::Area;

pub const NOT_AGREED: &str = "A janela ficou neste computador: o acordo não deixa o outro controlar este e ver o ecrã, ou ele não sabe mostrar janelas.";

impl Hub {
    /// O nó que se vê no monitor deste ponto, com a janela da projeção aberta.
    fn shown_at(&self, (x, y): (f64, f64)) -> Option<String> {
        let under = self.monitors.iter().find(|monitor| {
            let area = Area { x: monitor.x.into(), y: monitor.y.into(), width: monitor.width.into(), height: monitor.height.into() };
            area.holds(x, y)
        })?;
        self.projected.get(&under.name).filter(|node| self.peers.get(*node).is_some_and(|peer| peer.window.is_some())).cloned()
    }

    /// As regras de quem a pode levar, e para onde, são as de a largar numa porta.
    pub(super) fn window_landed(&mut self, window: isize, at: (f64, f64), injected: bool) {
        let dragger = std::mem::take(&mut self.window_share.dragger).confirmed(injected);
        let Some(node) = self.shown_at(at) else { return };
        if dragger != Dragger::Person && !(dragger.allows(&node) && self.admits(&node) && !self.room.crowded()) {
            return note("largada no monitor que mostra um nó, mas por quem não a pode levar para lá");
        }
        if !self.may_receive(&node) {
            note("largada no monitor que mostra um nó: o acordo ou a versão não deixam que passe");
            return self.warn_window(NOT_AGREED);
        }
        if self.peers[&node].showing.is_some() {
            note("largada no monitor que mostra um nó: esse nó já vê este ecrã");
            return self.warn_window(SEEN_THERE);
        }
        note("largada no monitor que mostra um nó: passa para ele");
        self.lift_wanted(node, window);
    }
}
