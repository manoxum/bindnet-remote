use std::time::Duration;

use tokio::time::Instant;

use super::screens::{follow, wanted};
use super::{Event, Hub};
use crate::clipboard;
use crate::link::record_picture;
use crate::screen;
use crate::wire::crowd::{read_crowd, read_cursors};
use crate::wire::frames::{
    AUDIO, CLIPBOARD, CLIPBOARD_REQUEST, CROWD, CURSORS, ENTER, HELD, HELLO, LEAVE, MOTION, POINTER, SENT_HOME, SHOW_MONITOR, SPEAKER, TEXT, UNLOCKED, VIDEO,
    VIEW, VIEW_INFO, VIEW_STOP,
};
use crate::wire::frames::{BUTTON, KEY, MAX_CLIPBOARD, SCROLL};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

/// Só se aceita texto que se pediu há pouco.
const ASKED: Duration = Duration::from_secs(5);

impl Hub {
    /// O que chega de outro nó. O acordo decide o que vale.
    pub fn frame(&mut self, node: &str, kind: u8, data: Vec<u8>) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        match kind {
            HELLO => self.greeted(node, &data),
            LEAVE => self.let_go(node),
            SENT_HOME => {
                let before = self.pilot.target();
                self.pilot.yield_to(peer);
                if self.pilot.target() != before {
                    self.crossed(before, None);
                }
            }
            ENTER | MOTION | POINTER | BUTTON | KEY | SCROLL | TEXT | HELD if peer.node.controls_me() => self.gesture(node, kind, &data),
            // Com a área de transferência desligada para este nó, ele também não a lê.
            CLIPBOARD_REQUEST if peer.node.drives_me() && peer.node.clipboard => self.copy_to(node),
            CLIPBOARD => self.paste(node, data),
            VIEW => self.share_with(node, &data),
            SHOW_MONITOR => self.show_monitor(node),
            VIEW_STOP => {
                eprintln!("o nó deixou de pedir a imagem");
                // Fechou o monitor que lhe dávamos: não se volta a abrir sozinho.
                if peer.monitor {
                    self.restore.note(node, |open| open.monitor = false);
                }
                peer.showing = None;
                peer.links.watch(peer.window.is_some());
                self.arrange();
            }
            // Vem de outro nó e segue para uma página: só passa inteiro.
            CROWD if read_crowd(&data).is_none() => {}
            CURSORS if read_cursors(&data).is_none() => {}
            // A imagem já vem do cabo: a do app, ainda a caminho, estragava-a.
            VIEW_INFO | VIDEO if peer.recording.is_some() => {}
            VIEW_INFO | VIDEO | AUDIO | CROWD | CURSORS | UNLOCKED => {
                if let Some((_, window)) = &peer.window {
                    if kind == VIDEO {
                        record_picture(&data);
                    }
                    window.send(kind, &data);
                    if kind == AUDIO && peer.usage.hear() {
                        self.tell(false);
                    }
                }
            }
            SPEAKER => self.speak(node, data),
            _ => {}
        }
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
        let (Some(peer), Ok(request)) = (self.peers.get_mut(node), serde_json::from_slice(data)) else { return };
        let mut request: ViewRequest = request;
        // Ver o ecrã principal exige o controle; o monitor extra vale pela sessão de ecrã
        // externo ou pelo clique daqui.
        let agreed = peer.node.controls_me() && peer.node.screen;
        if !(agreed || request.extend && (peer.offered || peer.node.shows_mine())) {
            let error = if request.extend {
                "No computador, abra Ecrãs e escolha «Usar» em Monitor extra.".into()
            } else {
                "O acordo de controle não inclui ver o ecrã.".into()
            };
            peer.links.send(VIEW_INFO, encode(&ViewInfo { error, ..ViewInfo::default() }));
            return;
        }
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
        peer.monitor = request.extend;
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

    /// Lê o que está copiado aqui e oferece-o a um nó, se for novo para ele.
    pub fn copy_to(&self, node: &str) {
        let (node, events) = (node.to_string(), self.events.clone());
        tokio::spawn(async move {
            if let Some(text) = clipboard::read().await {
                let _ = events.send(Event::Copied { node, text });
            }
        });
    }

    pub fn offer_clipboard(&mut self, node: &str, text: String) {
        if let Some(peer) = self.peers.get_mut(node)
            // Entre computadores não se repõe o que já lá está; num celular foi a pessoa que pediu.
            && (peer.node.mobile || peer.clipboard != text)
        {
            peer.links.send(CLIPBOARD, text.clone().into_bytes());
            peer.clipboard = text;
        }
    }

    fn paste(&mut self, node: &str, data: Vec<u8>) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let asked = peer.asked_clipboard.take().is_some_and(|at| at.elapsed() < ASKED);
        let Ok(text) = String::from_utf8(data) else { return };
        if peer.node.clipboard && (peer.node.drives_me() || asked) && text.len() <= MAX_CLIPBOARD && text != peer.clipboard {
            peer.clipboard.clone_from(&text);
            tokio::spawn(async move { clipboard::write(&text).await });
        }
    }

    pub fn request_clipboard(&mut self, node: &str) {
        if let Some(peer) = self.peers.get_mut(node)
            && peer.node.clipboard
            && !peer.node.mobile
        {
            peer.asked_clipboard = Some(Instant::now());
            peer.links.send(CLIPBOARD_REQUEST, vec![]);
        }
    }

    /// O cursor passou de um nó para outro (ou para este computador).
    pub fn crossed(&mut self, before: Option<String>, now: Option<String>) {
        if let Some(node) = before {
            self.request_clipboard(&node);
        }
        if let Some(node) = now
            && self.peers.get(&node).is_some_and(|peer| peer.node.clipboard && !peer.node.mobile)
        {
            self.copy_to(&node);
        }
        self.tell(false);
    }
}
