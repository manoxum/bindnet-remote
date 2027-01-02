use super::Hub;
use super::screens::{follow, wanted};
use crate::appwindow::origin::is_release;
use crate::link::record_picture;
use crate::screen;
use crate::wire::crowd::{read_crowd, read_cursors};
use crate::wire::frames::{
    AUDIO, AWAY, BLOCKED, BUTTON, CARRY, CLIPBOARD, CLIPBOARD_REQUEST, CROWD, CURSORS, DEBUG_ANSWER, ENTER, HELD, HELLO, KEY, LEAVE, MOTION, POINTER, SCROLL,
    SENT_HOME, SHOW_MONITOR, SPEAKER, TEXT, UAC, UAC_ANSWER, UAC_ENROL, UAC_GESTURE, UAC_VIEW, UNLOCK_TOLD, UNLOCKED, VIDEO, VIEW, VIEW_INFO, VIEW_STOP,
    WINDOW_MOVE, WINDOW_OPEN, WINDOW_RESIZE,
};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

impl Hub {
    /// O que chega de outro nó. O acordo decide o que vale.
    pub fn frame(&mut self, node: &str, kind: u8, data: Vec<u8>) {
        if kind == ENTER {
            self.note_enter(node);
            if self.shuts_out(node) {
                return self.turn_away(node);
            }
        }
        // Com a pergunta do empréstimo à vista, só quem está sentado aqui lhe responde.
        if self.asking_consent() && matches!(kind, MOTION | POINTER | BUTTON | SCROLL | KEY | TEXT | UAC_GESTURE) && !is_release(kind, &data) {
            return;
        }
        let taken = self.session_takes(node, kind, &data);
        let Some(peer) = self.peers.get_mut(node).filter(|_| !taken) else { return };
        match kind {
            HELLO => self.greeted(node, &data),
            LEAVE => self.let_go(node),
            SENT_HOME => {
                let before = self.pilot.target();
                self.pilot.yield_to(peer, "o nó mandou o rato para casa (UAC ou ecrã bloqueado, ou alguém mexeu no computador dele)");
                if self.pilot.target() != before {
                    self.crossed(before, None);
                }
            }
            ENTER | MOTION | POINTER | BUTTON | KEY | SCROLL | TEXT | HELD if peer.lent && !peer.node.drives_me() => self.lent_gesture(node, kind, &data),
            ENTER | MOTION | POINTER | BUTTON | KEY | SCROLL | TEXT | HELD if peer.node.controls_me() => {
                if matches!(kind, BUTTON | KEY | HELD) {
                    self.room.stuck.heard(node, tokio::time::Instant::now());
                }
                if !self.landing_takes(node, kind, &data) && !self.refuses_now(kind) && !self.window_gesture(node, kind, &data) {
                    self.gesture(node, kind, &data);
                }
                self.reach_follows(node, kind, &data);
                if kind == ENTER {
                    self.entered_through(node, &data);
                    self.tell_blocked(node);
                    self.tell_uac(node);
                }
            }
            BLOCKED => self.node_blocked(node, &data),
            UAC => self.node_uac(node, &data),
            UAC_GESTURE if peer.node.controls_me() => self.uac_gesture(node, data),
            UAC_VIEW => self.node_uac_view(node, &data),
            #[cfg(test)]
            crate::wire::frames::UNLOCK_PIN => super::uac::ASKED.with_borrow_mut(|asked| asked.push(data)),
            UNLOCK_TOLD => self.unlock_told(node, &data),
            UAC_ENROL => self.uac_enrol_frame(node, &data),
            UAC_ANSWER if peer.node.controls_me() => self.uac_view_answered(node, data),
            AWAY => {
                if let Some(peer) = self.peers.get_mut(node) {
                    peer.away = Some(tokio::time::Instant::now());
                }
            }
            CARRY => self.carry_frame(node, &data),
            DEBUG_ANSWER => self.debug_answered(node, &data),
            WINDOW_OPEN => self.show_window(node, &data),
            WINDOW_RESIZE => self.resize_window(node, &data),
            WINDOW_MOVE => self.window_move(node, &data),
            // Com a área de transferência desligada para este nó, ele também não a lê.
            CLIPBOARD_REQUEST if peer.node.drives_me() && peer.node.syncs() => self.answer_clipboard(node),
            CLIPBOARD => self.paste(node, data),
            VIEW => self.share_with(node, &data),
            SHOW_MONITOR => self.show_monitor(node),
            VIEW_STOP => {
                eprintln!("o nó deixou de pedir a imagem");
                // Fechou o monitor que lhe dávamos: não se volta a abrir sozinho.
                let was = std::mem::take(&mut peer.monitor);
                if was {
                    self.restore.note(node, |open| open.monitor = false);
                }
                (peer.showing, peer.windowed) = (None, false);
                peer.links.watch(peer.window.is_some());
                if was {
                    self.drop_screen(node);
                }
                self.end_window(node);
                self.arrange();
            }
            // Vem de outro nó e segue para uma página: só passa inteiro.
            CROWD if read_crowd(&data).is_none() => {}
            CURSORS if read_cursors(&data).is_none() => {}
            // A imagem já vem do cabo: a do app, ainda a caminho, estragava-a.
            VIEW_INFO | VIDEO if peer.recording.is_some() => {}
            // Um pedido sobre a janela é para o agente: nunca segue para a página.
            VIEW_INFO if let Some(state) = super::windows::window_asked(&data) => self.apply_window_state(node, &state),
            // O ícone de origem: confere-se e junta-se o do Bindnet; nunca segue como veio.
            VIEW_INFO if let Some(icon) = crate::preview::badge::read(&data) => {
                if let Some((_, window)) = peer.window.as_ref().filter(|_| peer.frameless) {
                    let window = window.clone();
                    self.viewer_icon(node, &window, Some(icon));
                }
            }
            VIEW_INFO | VIDEO | AUDIO | CROWD | CURSORS | UNLOCKED => {
                if let Some((_, window)) = &peer.window {
                    if kind == VIDEO {
                        record_picture(&data);
                    }
                    window.send(kind, &data);
                    // Repetido com o aviso do UAC: uma janela aberta a meio também fica a saber.
                    if kind == VIEW_INFO {
                        peer.tell_refusal();
                    }
                    if kind == AUDIO && peer.usage.hear() {
                        self.tell(false);
                    }
                }
            }
            SPEAKER => self.speak(node, data),
            _ => {}
        }
    }

    /// Quem via o monitor fechou-o: o ecrã virtual sai já, senão o rato entra nele em vez de
    /// atravessar a borda. O clique que o deu continua a valer e um novo pedido volta a criá-lo.
    fn drop_screen(&self, node: &str) {
        let (host, node) = (self.host.clone(), node.to_string());
        tokio::spawn(async move { host.drop_monitor(&node).await });
    }

    /// Acabada a sessão de ecrã externo, o monitor dela sai. Perder a ligação não a acaba.
    pub fn keep_monitors(&self) {
        let nodes: Vec<String> = self
            .peers
            .values()
            .filter(|peer| !peer.unseated.monitor && (peer.offered || peer.monitor || peer.node.shows_mine()))
            .map(|peer| peer.node.id.clone())
            .collect();
        let host = self.host.clone();
        tokio::spawn(async move { host.keep_monitors(&nodes).await });
    }

    fn share_with(&mut self, node: &str, data: &[u8]) {
        // O destino de um espelho que muda é este pedido que o confirma.
        if self.move_view(node) {
            return;
        }
        let (Some(peer), Ok(request)) = (self.peers.get_mut(node), serde_json::from_slice(data)) else { return };
        let mut request: ViewRequest = request;
        peer.usage.shown_projected = request.projected && !request.extend;
        // Sair do monitor não precisa de acordo nenhum, mesmo que o pedido seguinte seja recusado.
        if peer.monitor && !request.extend {
            (peer.monitor, peer.showing) = (false, None);
            self.restore.note(node, |open| open.monitor = false);
            self.drop_screen(node);
            self.arrange();
        }
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Ver o ecrã principal exige o controle; o monitor extra vale pela sessão de ecrã
        // externo ou pelo clique daqui.
        let agreed = peer.node.controls_me() && peer.node.screen || peer.lent;
        if !(agreed || request.extend && (peer.offered || peer.node.shows_mine())) {
            let error = if request.extend {
                "No computador, abra Ecrãs e escolha «Usar» em Monitor extra.".into()
            } else {
                "O acordo de controle não inclui ver o ecrã.".into()
            };
            peer.links.send(VIEW_INFO, encode(&ViewInfo { error, ..ViewInfo::default() }));
            return;
        }
        // O visor é de uma janela solta: nunca passa a ver o ecrã inteiro.
        if self.view_window(node, request, agreed) {
            return;
        }
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Retirado da grelha: a imagem que a janela ainda pede não o volta a abrir.
        if request.extend && peer.unseated.monitor {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { error: "O monitor extra foi retirado no outro computador.".into(), ..ViewInfo::default() }));
            return;
        }
        if !request.extend && !self.admits(node) {
            let error = self.full();
            self.peers[node].links.send(VIEW_INFO, encode(&ViewInfo { error, ..ViewInfo::default() }));
            return;
        }
        let Some(peer) = self.peers.get_mut(node) else { return };
        peer.links.watch(true);
        peer.usage.heard = request.audio;
        // Largar a anterior primeiro: cada pedido começa por uma imagem inteira.
        peer.showing = None;
        (peer.monitor, peer.windowed) = (request.extend, false);
        peer.expecting &= !request.extend;
        peer.hears = request.extend && request.audio;
        request.audio &= !request.extend;
        eprintln!("imagem pedida por um nó; monitor extra: {}", request.extend);
        let wanted = wanted(&peer.node, &self.cells);
        let work = screen::stream(self.casts.clone(), node.to_string(), request, wanted, peer.links.clone());
        peer.showing = Some(follow(&self.events, node, work));
        // Uma janela nova ainda não sabe quem cá está.
        self.room.forget(node);
        // A borda deixa de levar o rato a um nó que passou a ser monitor.
        self.arrange();
    }

    /// O cursor passou de um nó para outro (ou para este computador).
    pub fn crossed(&mut self, before: Option<String>, now: Option<String>) {
        if let Some(node) = before {
            self.request_clipboard(&node);
        }
        if let Some(node) = now
            && self.peers.get(&node).is_some_and(|peer| peer.node.syncs() && !peer.node.mobile)
        {
            self.visited(&node);
            drop(self.copy_to(&node));
        }
        self.tell(false);
    }
}
