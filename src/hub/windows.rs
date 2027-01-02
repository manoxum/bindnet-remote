use super::{Hub, peer::Task, phones::again};

mod drop;
mod state;
use state::place_where_dropped;
pub(super) use state::window_asked;
mod stop;
mod withdraw;
use crate::appwindow::protocol;
use crate::phone::adb;
use crate::screen::{self, viewer::Event};
use crate::wire::frames::{
    BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, KEY, LEAVE, POINTER, SCROLL, SHOW_MONITOR, UAC_LINK, UAC_REFUSE, UAC_REPLY, UNLOCK, UNLOCK_ASK, VIEW, VIEW_INFO,
    VIEW_STOP, WINDOW_RESIZE,
};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

impl Hub {
    /// «Ver ecrã» no painel.
    pub fn show(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.node.screen && peer.node.is_mine_to_control()) else { return };
        (peer.awaiting_pin, peer.unseated.view, peer.unseated.guest_window) = (false, false, false);
        peer.viewer_cancelled = false;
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
        peer.expecting = peer.node.mobile && !peer.monitor;
        if !peer.unsent {
            peer.links.send(SHOW_MONITOR, vec![]);
        }
        // Um celular por cabo abre o app sozinho (já ligado não: perdia o pedido). Sem saber qual é o
        // aparelho dele não se abre nada: o adb abria-o no único que houvesse, mesmo sendo outro.
        let serial = peer.phone.as_ref().map(|phone| phone.serial.clone()).unwrap_or_else(|| peer.node.adb_serial.clone());
        if peer.node.mobile && peer.unsent && !serial.is_empty() {
            tokio::spawn(adb::open_monitor(serial));
        }
    }

    /// Desliga o monitor dado aqui; a borda volta a levar o rato. Só um novo «Estender» o repõe.
    pub fn stop_monitor(&mut self, node: &str) {
        if self.pending_monitor.as_deref() == Some(node) {
            self.pending_monitor = None;
        }
        let Some(peer) = self.peers.get_mut(node) else { return };
        (peer.offered, peer.unsent, peer.unseated.monitor) = (false, false, true);
        if std::mem::take(&mut peer.monitor) {
            peer.showing = None;
            if peer.node.mobile {
                peer.links.send(VIEW_STOP, br#"{"extend":true}"#.to_vec());
            } else {
                let gone = ViewInfo { error: "O monitor extra foi desligado no outro computador.".into(), close: true, ..ViewInfo::default() };
                peer.links.send(VIEW_INFO, encode(&gone));
            }
        }
        peer.links.watch(peer.window.is_some());
        self.restore.note(node, |open| open.monitor = false);
        self.keep_monitors();
        self.arrange();
        self.tell(false);
    }

    /// Outro computador quer que este seja um monitor dele.
    pub fn show_monitor(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.window.is_none()) else { return };
        (peer.unseated.guest_window, peer.viewer_cancelled) = (true, false);
        if let Err(problem) = self.viewer.open(node, &peer.node.name, true) {
            self.problems.network = format!("Não foi possível abrir o monitor extra: {problem:#}");
        }
    }

    /// O que vem de uma janela aberta neste computador.
    pub fn window(&mut self, event: Event) {
        match event {
            Event::Opened { node, window, screen } => {
                let Some(peer) = self.peers.get_mut(&node) else { return };
                if std::mem::take(&mut peer.viewer_cancelled) {
                    return screen.send(VIEW_INFO, &encode(&ViewInfo { close: true, ..ViewInfo::default() }));
                }
                // Retirado da grelha enquanto a janela abria: largada, ela fecha-se.
                if peer.unseated.view && !peer.unseated.guest_window {
                    return;
                }
                self.hint_exit(&node, &screen);
                let Some(peer) = self.peers.get_mut(&node) else { return };
                // Um monitor extra não controla o outro: basta estar ligado.
                if !peer.visible() && (peer.node.is_mine_to_control() || !peer.connected()) {
                    let error = super::resume::absent(peer).into();
                    return self.refuse_window(&node, &screen, error);
                }
                peer.links.watch(true);
                if peer.frameless {
                    screen.send(VIEW_INFO, protocol::FRAMELESS);
                    place_where_dropped(&screen);
                }
                peer.window = Some((window, screen));
                peer.clip.inbound.viewing(true);
                peer.usage.opened();
                peer.tell_window();
                // Até chegar o da aplicação de origem, o visor leva o ícone do Bindnet.
                if let Some((_, screen)) = peer.window.as_ref().filter(|_| peer.frameless) {
                    let screen = screen.clone();
                    self.viewer_icon(&node, &screen, None);
                }
                self.allow_drop(&node, window);
            }
            Event::Closed { node, window } => {
                let Some(peer) = self.peers.get_mut(&node).filter(|peer| peer.window.as_ref().is_some_and(|(id, _)| *id == window)) else { return };
                (peer.window, peer.recording, peer.frameless, peer.borrowed) = (None, None, false, false);
                self.restore.note(&node, |open| open.view = false);
                peer.clip.inbound.viewing(false);
                peer.links.watch(peer.showing.is_some());
                peer.drive(LEAVE, vec![]);
                peer.links.send(VIEW_STOP, vec![]);
                // Fechada a janela de um monitor projetado, o monitor volta a ser deste computador.
                peer.escape = None;
                self.unproject_node(&node);
            }
            Event::Frame { node, kind, data } => self.window_frame(&node, kind, data),
            Event::Dropped(dropped) => self.dropped(*dropped),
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
        if kind == UAC_REPLY {
            return self.uac_replied(node, &data);
        }
        if kind == UNLOCK_ASK {
            return self.unlock_said(node, data);
        }
        if kind == UAC_LINK {
            return if self.peers.get(node).is_some_and(super::Peer::shows_prompts) {
                self.uac_watch(node)
            };
        }
        let data = self.mark_projected(node, kind, data);
        self.watch_exit(node, kind, &data);
        // O pedido de imagem passa sempre: quem mostra é que decide.
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.window.is_some() && peer.takes(kind)) else { return };
        if kind == UNLOCK {
            return self.unlock(node, &data);
        }
        peer.usage.window(kind, &data);
        // O pedido fica guardado: a imagem começa assim que se entrar.
        if peer.gated() && kind != LEAVE {
            peer.explain_bar(kind);
            peer.clip.relay.window(CLIPBOARD_REQUEST, None);
            return;
        }
        peer.clip.relay.window(kind, peer.window.as_ref().map(|(id, _)| *id));
        match (kind, peer.phone.as_ref().filter(|_| peer.by_adb().is_some())) {
            (POINTER | BUTTON | KEY | SCROLL | LEAVE, _) => peer.drive(kind, data),
            // Só a janela solta, e só a uma origem que o saiba fazer.
            (WINDOW_RESIZE, _) if peer.frameless && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_resizes) => {
                peer.links.send(WINDOW_RESIZE, data);
            }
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
            (CLIPBOARD, None) if peer.node.syncs() && !peer.node.mobile => drop(self.copy_to(node)),
            (CLIPBOARD_REQUEST, _) => self.request_clipboard(node),
            (UAC_REFUSE, _) => peer.refuse_prompt(),
            _ => {}
        }
    }
}
