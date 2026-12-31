//! «Projetar neste monitor»: um monitor daqui mostra o ecrã de um nó já controlado, na sua
//! própria célula da grelha (em vez do ladrilho «Este»), em ecrã inteiro. O rato, o teclado e o
//! largar ficheiros no visor já funcionam como na janela solta; aqui só se liga o monitor ao nó.
use super::super::Hub;
use super::derive;
use crate::wire::frames::{LEAVE, VIEW_INFO, VIEW_STOP};
use crate::wire::messages::{ViewInfo, encode};

impl Hub {
    /// O clique em «Projetar neste monitor», com um nó já controlado.
    pub(in crate::hub) fn project_monitor(&mut self, node: &str, monitor: &str) {
        if !self.monitors.iter().any(|found| found.name == monitor) {
            return;
        }
        // Com vários monitores, sobra sempre um seu. Com um só, o nó cobre-o: sai-se pelas
        // saídas de `exit.rs`, pela janela ou pelo acordo.
        let taken = self.projected.keys().filter(|found| found.as_str() != monitor).count();
        if self.monitors.len() > 1 && taken + 1 >= self.monitors.len() {
            self.problems.network = "Este computador tem de ficar com pelo menos um monitor seu.".into();
            return;
        }
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.screen && peer.node.is_mine_to_control()) else { return };
        (peer.viewer_cancelled, peer.usage.windowless) = (false, None);
        match self.viewer.open_projected(node, &peer.node.name, monitor) {
            Ok(()) => {
                // A posição física do monitor não muda: só o que a grelha mostra lá.
                self.projected.insert(monitor.to_string(), node.to_string());
                // Uma falha curta (rede ou este Bindnet a reiniciar) repõe-se sozinha, como «Estender».
                self.restore.note(node, |open| open.project = monitor.to_string());
                // O piloto passa a tratar esse monitor como tendo este nó ao lado, em qualquer
                // borda (gates de ficheiros/janelas e a navegação do rato).
                self.refresh_projected();
                self.arrange();
                self.tell(true);
            }
            Err(problem) => self.problems.network = format!("Não foi possível projetar o ecrã: {problem:#}"),
        }
    }

    /// «Parar»: fecha o visor e devolve o monitor a este computador.
    pub(in crate::hub) fn unproject_monitor(&mut self, monitor: &str) {
        let Some(node) = self.projected.remove(monitor) else { return };
        self.restore.note(&node, |open| open.project = String::new());
        self.refresh_projected();
        self.close_projected_window(&node, "O monitor voltou a ser deste computador.");
        self.arrange();
        self.tell(true);
    }

    /// «Parar» pedido do painel (sem saber de que monitor): devolve todos os que esse nó usa.
    pub(in crate::hub) fn unproject_node(&mut self, node: &str) {
        let gone: Vec<String> = self.projected.iter().filter(|(_, owner)| owner.as_str() == node).map(|(monitor, _)| monitor.clone()).collect();
        for monitor in gone {
            self.unproject_monitor(&monitor);
        }
    }

    /// Perdida a ligação ou o acordo, o monitor não pode ficar à espera de um nó que já não há.
    pub(in crate::hub) fn unproject_lost(&mut self, node: &str) {
        let gone: Vec<String> = self.projected.iter().filter(|(_, owner)| owner.as_str() == node).map(|(monitor, _)| monitor.clone()).collect();
        if gone.is_empty() {
            return;
        }
        for monitor in gone {
            self.projected.remove(&monitor);
        }
        self.restore.note(node, |open| open.project = String::new());
        self.refresh_projected();
        self.close_projected_window(node, "A ligação a esse nó acabou: o monitor voltou a ser deste computador.");
        self.arrange();
        self.tell(true);
    }

    /// Recalcula a célula de cada monitor e aplica-a ao piloto: para chamar depois de mudar
    /// `self.projected` sem mexer na disposição física dos monitores (isso é só o `lay_out`).
    pub(super) fn refresh_projected(&mut self) {
        let cells = derive(&self.monitors, &self.cells);
        self.apply_projected(&cells);
        #[cfg(all(windows, not(test)))]
        self.take_system_keys();
    }

    /// Os visores de projeção daqui, pelo título que a janela leva (ver `viewer_keys`).
    #[cfg(all(windows, not(test)))]
    pub(super) fn take_system_keys(&self) {
        let title = |node: &String| self.peers.get(node).map(|peer| (format!("{}{}", crate::appwindow::protocol::VIEWER_MARK, peer.node.name), node.clone()));
        crate::input::take_system_keys(self.viewer.events.clone(), self.projected.values().filter_map(title).collect());
    }

    /// Fecha a janela da projeção e faz o que se faria se a fechassem à mão: larga o que ficou
    /// premido do outro lado e deixa de pedir a imagem. O `Closed` dela já não a encontra.
    fn close_projected_window(&mut self, node: &str, why: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.escape = None;
        let Some((_, window)) = peer.window.take() else {
            // Ainda a abrir: fecha-se quando chegar (qualquer visor novo limpa a marca).
            peer.viewer_cancelled = true;
            return;
        };
        window.send(VIEW_INFO, &encode(&ViewInfo { error: why.into(), close: true, ..ViewInfo::default() }));
        (peer.recording, peer.frameless, peer.borrowed) = (None, false, false);
        peer.clip.inbound.viewing(false);
        peer.drive(LEAVE, vec![]);
        peer.links.send(VIEW_STOP, vec![]);
        peer.links.watch(peer.showing.is_some());
    }
}
