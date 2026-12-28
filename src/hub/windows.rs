use super::{Hub, peer::Peer, peer::Task, phones::again};
use crate::ipc::Node;
use crate::phone::adb;
use crate::screen::{self, viewer::Event};
use crate::wire::frames::{BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, KEY, LEAVE, POINTER, SCROLL, SHOW_MONITOR, UNLOCK, VIEW, VIEW_INFO, VIEW_STOP};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

impl Hub {
    /// «Ver ecrã» no painel.
    pub fn show(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.screen && peer.node.is_mine_to_control()) else { return };
        (peer.awaiting_pin, peer.unseated.view, peer.unseated.guest_window) = (false, false, false);
        match self.viewer.open(node, &peer.node.name, false) {
            Ok(()) => self.restore.note(node, |open| open.view = true),
            Err(problem) => self.problems.network = format!("Não foi possível abrir a janela do ecrã: {problem:#}"),
        }
    }

    /// O clique é a autorização, seja qual for o sentido do acordo: o nó só vê o monitor novo.
    pub fn offer_monitor(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else {
            self.pending_monitor = Some(node.into());
            return;
        };
        (peer.offered, peer.awaiting_pin, peer.unseated.monitor) = (true, false, false);
        self.restore.note(node, |open| open.monitor = true);
        peer.unsent = !peer.connected() || peer.out_of_sight();
        if !peer.unsent {
            peer.links.send(SHOW_MONITOR, vec![]);
        }
        // Um celular ligado por cabo abre o app sozinho; sem adb, abre-o a pessoa. Com ele já
        // ligado não se abre outra vez: recomeçar o ecrã perdia o pedido.
        let serial = peer.phone.as_ref().map(|phone| phone.serial.clone()).unwrap_or_else(|| peer.node.adb_serial.clone());
        if peer.node.mobile && peer.unsent {
            tokio::spawn(adb::open_monitor(serial));
        }
    }

    /// Outro computador quer que este seja um monitor dele.
    pub fn show_monitor(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.window.is_none()) else { return };
        peer.unseated.guest_window = true;
        if let Err(problem) = self.viewer.open(node, &peer.node.name, true) {
            self.problems.network = format!("Não foi possível abrir o monitor extra: {problem:#}");
        }
    }

    /// O que vem de uma janela aberta neste computador.
    pub fn window(&mut self, event: Event) {
        match event {
            Event::Opened { node, window, screen } => {
                let Some(peer) = self.peers.get_mut(&node) else { return };
                // Retirado da grelha enquanto a janela abria: largada, ela fecha-se.
                if peer.unseated.view && !peer.unseated.guest_window {
                    return;
                }
                // Um monitor extra não controla o outro: basta estar ligado.
                if !peer.visible() && (peer.node.is_mine_to_control() || !peer.connected()) {
                    let error = "O outro nó não está ligado agora. Feche esta janela e volte a tentar.".into();
                    return screen.send(VIEW_INFO, &encode(&ViewInfo { error, ..ViewInfo::default() }));
                }
                peer.links.watch(true);
                peer.window = Some((window, screen));
                peer.usage.opened();
                peer.tell_window();
            }
            Event::Closed { node, window } => {
                let Some(peer) = self.peers.get_mut(&node).filter(|peer| peer.window.as_ref().is_some_and(|(id, _)| *id == window)) else { return };
                (peer.window, peer.recording) = (None, None);
                self.restore.note(&node, |open| open.view = false);
                peer.links.watch(peer.showing.is_some());
                peer.drive(LEAVE, vec![]);
                peer.links.send(VIEW_STOP, vec![]);
            }
            Event::Frame { node, kind, data } => self.window_frame(&node, kind, data),
        }
    }

    /// O celular passou a chegar por outro caminho (cabo ou app): a janela aberta pede de novo a imagem.
    pub(super) fn view_again(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.recording = None;
        if let Some(request) = peer.usage.view().filter(|_| peer.window.is_some()) {
            self.window_frame(node, VIEW, encode(&request));
        }
    }

    fn window_frame(&mut self, node: &str, kind: u8, data: Vec<u8>) {
        // O pedido de imagem passa sempre: quem mostra é que decide.
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.window.is_some() && (kind == VIEW || peer.node.is_mine_to_control())) else { return };
        if kind == UNLOCK {
            return self.unlock(node, &data);
        }
        peer.usage.window(kind, &data);
        // O pedido fica guardado: a imagem começa assim que se entrar.
        if peer.gated() && kind != LEAVE {
            peer.explain_bar(kind);
            return;
        }
        match (kind, peer.phone.as_ref().filter(|_| peer.by_adb().is_some())) {
            (POINTER | BUTTON | KEY | SCROLL | LEAVE, _) => peer.drive(kind, data),
            (VIEW, None) if !peer.node.mobile => {
                if let Some(why) = again(&data) {
                    eprintln!("a janela pediu a imagem outra vez: {why}");
                }
                peer.links.send(VIEW, data);
            }
            (VIEW, phone) => {
                let (Ok(request), Some((_, window))) = (serde_json::from_slice::<ViewRequest>(&data), peer.window.clone()) else { return };
                if request.extend {
                    let error = "Um celular não tem monitor extra visto daqui: escolha-o no próprio celular.".into();
                    return window.send(VIEW_INFO, &encode(&ViewInfo { error, ..ViewInfo::default() }));
                }
                if let Some(why) = again(&data) {
                    eprintln!("a janela pediu a imagem outra vez: {why}");
                }
                peer.recording = None;
                let Some(phone) = phone else {
                    peer.links.send(VIEW, data);
                    return;
                };
                let serial = phone.serial.clone();
                // O app pode ter começado antes de o cabo estar pronto: gravava para ninguém e ocupava o codificador.
                peer.links.send(VIEW_STOP, vec![]);
                // Um ecrã apagado não dá imagem; acordá-lo não a faz esperar.
                let waking = serial.clone();
                tokio::spawn(async move { adb::wake(&waking).await });
                peer.recording = Some(Task::spawn(screen::show_phone(serial, request, window)));
            }
            // A janela ganhou e perdeu o foco.
            (CLIPBOARD, None) if peer.node.clipboard && !peer.node.mobile => self.copy_to(node),
            (CLIPBOARD_REQUEST, _) => self.request_clipboard(node),
            _ => {}
        }
    }
}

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
