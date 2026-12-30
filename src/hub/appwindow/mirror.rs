//! Do lado que mostra: o visor largado numa porta muda o espelho, nunca é espelhado. Para a origem,
//! termina; para um terceiro, pede-se à origem, sem este computador ganhar nada com isso.
use crate::appwindow::log::note;
use crate::appwindow::protocol::VIEWER_MARK;
use crate::hub::Hub;
use crate::wire::frames::{Side, VIEW_INFO, WINDOW_MOVE};
use crate::wire::messages::{ViewInfo, encode};

const NOT_A_MIRROR: &str = "Um visor não se espelha: só a janela de um espelho se pode mudar de computador.";
const OLD_ORIGIN: &str = "O espelho não mudou: o computador de origem tem um Bindnet que não sabe mudá-lo. Atualize-o.";

impl Hub {
    /// Que nó está para lá de cada borda: primeiro quem entrou por ela, depois a grelha.
    pub(super) fn beside(&self) -> Vec<(Side, String)> {
        let entered = self.peers.values().filter_map(|peer| Some((peer.entered_by?, peer.node.id.clone())));
        entered.chain(self.pilot.neighbours(&self.peers)).collect()
    }

    /// As bordas por onde um visor daqui pode sair: com um espelho aberto, as de todos os vizinhos.
    pub(in crate::hub) fn mirror_sides(&self) -> Vec<(Side, String)> {
        if !self.peers.values().any(|peer| peer.frameless && peer.window.is_some()) {
            return vec![];
        }
        let mut sides = self.beside();
        sides.retain(|(_, node)| self.peers.get(node).is_some_and(|peer| peer.connected() && !peer.node.mobile));
        sides
    }

    pub(in crate::hub) fn mirror_dropped(&mut self, title: &str, sides: &[Side], injected: bool) {
        let dragger = std::mem::take(&mut self.window_share.dragger).confirmed(injected);
        let named = |name: &str| title.strip_prefix(VIEWER_MARK) == Some(name);
        let mirrors = self.peers.iter().filter(|(_, peer)| peer.frameless && peer.window.is_some() && named(&peer.node.name));
        let mirrors: Vec<String> = mirrors.map(|(id, _)| id.clone()).collect();
        let [origin] = &mirrors[..] else { return self.warn_window(NOT_A_MIRROR) };
        let reached: Vec<String> = self.mirror_sides().into_iter().filter(|(side, _)| sides.contains(side)).map(|(_, node)| node).collect();
        if reached.contains(origin) {
            note("visor largado para o lado da origem: o espelho termina");
            if let Some((_, window)) = &self.peers[origin].window {
                window.send(VIEW_INFO, &encode(&ViewInfo { close: true, ..ViewInfo::default() }));
            }
            return;
        }
        let Some(to) = reached.iter().find(|node| dragger.allows(node)) else { return note("visor largado numa borda sem destino para quem o arrastou") };
        let greeting = |node: &str| self.peers[node].greeting.as_ref();
        if !greeting(origin).is_some_and(|greeting| greeting.can.window_moves) {
            return self.mirror_failed(origin, OLD_ORIGIN);
        }
        let Some(boot) = greeting(to).map(|greeting| greeting.boot.clone()).filter(|boot| !boot.is_empty()) else {
            return self.mirror_failed(origin, super::moving::OLD_TARGET);
        };
        note("pede-se à origem que passe o espelho a outro computador");
        self.peers[origin].links.send(WINDOW_MOVE, serde_json::json!({ "to": boot }).to_string().into_bytes());
    }

    /// Diz no próprio visor e no painel porque o espelho ficou onde estava.
    fn mirror_failed(&mut self, origin: &str, why: &'static str) {
        if let Some((_, window)) = &self.peers[origin].window {
            window.send(VIEW_INFO, &encode(&ViewInfo { error: why.into(), gone: 10, ..ViewInfo::default() }));
        }
        self.warn_window(why);
    }
}
