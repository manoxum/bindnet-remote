//! De quem é o arrasto, porque é que uma janela largada não passa, e o que se diz à pessoa.
use crate::appwindow::drag::{Dragger, Hand};
use crate::appwindow::log::note;
use crate::hub::Hub;
use crate::wire::frames::Side;

pub const SEEN_THERE: &str = "A janela não passou: o outro computador já vê este ecrã. Feche lá «Ver ecrã» ou o monitor extra e arraste outra vez.";
pub const SEEING_HERE: &str = "A janela não abriu: este computador já mostra um ecrã desse nó. Feche «Ver ecrã» e arraste outra vez.";

impl Hub {
    pub(in crate::hub) fn drag_started(&mut self, injected: bool) {
        self.window_share.dragger = Dragger::of(injected, &self.hands());
    }

    /// Quem, de fora, tem um botão premido aqui ou mexeu há pouco.
    pub(in crate::hub) fn hands(&self) -> Vec<Hand> {
        self.peers.iter().map(|(id, peer)| Hand { node: id.clone(), holds: peer.held.buttons(), steers: peer.is_steering_me() }).collect()
    }

    /// O nó para onde a janela largada nestas bordas vai; sem nenhum, regista porquê.
    pub(super) fn receiver_of(&mut self, sides: &[Side], injected: bool) -> Option<String> {
        let dragger = std::mem::take(&mut self.window_share.dragger).confirmed(injected);
        let at_side: Vec<String> = self.window_sides().into_iter().filter(|(side, _)| sides.contains(side)).map(|(_, node)| node).collect();
        let mut theirs: Vec<String> = at_side.iter().filter(|node| dragger.allows(node)).cloned().collect();
        // Com várias pessoas a controlar, nenhuma leva janelas.
        if dragger != Dragger::Person {
            theirs.retain(|node| self.admits(node) && !self.room.crowded());
        }
        let free = theirs.iter().find(|node| self.peers[*node].showing.is_none()).cloned();
        if free.is_none() {
            if dragger == Dragger::Unknown {
                note("arrasto feito à distância sem se saber por quem: não passa");
            } else if at_side.is_empty() {
                note("o nó dessa borda já não pode receber (acordo, ligação ou versão)");
            } else if theirs.is_empty() {
                note("arrasto feito por um nó: a janela só passa para ele próprio, sem mais ninguém a controlar");
            } else {
                note("não passou: esse nó já vê este ecrã");
                self.warn_window(SEEN_THERE);
            }
        }
        free
    }

    /// As bordas que recebem e, por nó ligado, o que o impede de receber; registado quando muda.
    pub(super) fn report_targets(&mut self, sides: &[Side]) {
        let beside = self.pilot.neighbours(&self.peers);
        let mut line = format!("bordas que recebem janelas: {sides:?}");
        for (id, peer) in self.peers.iter().filter(|(_, peer)| peer.connected()) {
            let gate = self.gate(id);
            let at: Vec<Side> = peer.entered_by.into_iter().chain(beside.iter().filter(|(_, node)| node == id).map(|(side, _)| *side)).collect();
            let (name, controls, screen, shows) = (&peer.node.name, gate.controls_me, gate.screen, gate.shows_windows);
            line += &format!("; {name}: na borda {at:?}, controla este {controls}, vê o ecrã {screen}, mostra janelas {shows}");
        }
        if line != self.window_share.aimed {
            note(&line);
            self.window_share.aimed = line;
        }
    }

    pub(super) fn warn_window(&mut self, text: &'static str) {
        self.window_share.notice = text;
        self.tell(false);
    }

    /// O aviso dura enquanto houver o que o causou.
    pub(super) fn clear_notice(&mut self) {
        if self.peers.values().all(|peer| peer.showing.is_none() && peer.window.is_none()) {
            self.window_share.notice = "";
        }
    }

    pub(in crate::hub) fn window_notice(&self) -> &'static str {
        self.window_share.notice
    }
}
