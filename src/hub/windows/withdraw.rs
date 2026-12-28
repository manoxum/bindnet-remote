use crate::hub::Peer;
use crate::ipc::Node;
use crate::wire::frames::{VIEW_INFO, VIEW_STOP};
use crate::wire::messages::{ViewInfo, encode};

impl Peer {
    /// O acordo encolheu com a sessão aberta: a imagem que ele deixou de cobrir acaba já.
    pub fn withdraw(&mut self, node: &Node) {
        let gives = |node: &Node| node.controls_me() && node.screen;
        let takes = |node: &Node| node.is_mine_to_control() && node.screen;
        let told = || encode(&ViewInfo { error: "O acordo de controle já não inclui ver o ecrã.".into(), ..ViewInfo::default() });
        if gives(&self.node) && !gives(node) && !self.monitor && self.showing.take().is_some() {
            self.links.send(VIEW_INFO, told());
        }
        if takes(&self.node) && !takes(node) {
            self.recording = None;
            // Com ecrã externo, a janela pode ser o monitor extra dele.
            if !node.uses_mine()
                && let Some((_, window)) = self.window.take()
            {
                window.send(VIEW_INFO, &told());
                self.links.send(VIEW_STOP, vec![]);
            }
        }
        self.links.watch(self.showing.is_some() || self.window.is_some());
    }
}
