//! As saídas locais de «Projetar neste monitor»: com um só ecrã, o nó cobre tudo o que há aqui. Fecha-se
//! a janela, mantém-se Esc premida, ou, com a ligação caída, espera-se pelo fim da contagem.
use std::time::Duration;

use tokio::time::Instant;

use super::super::Hub;
use super::super::resume::GRACE;
use crate::screen::viewer::Screen;
use crate::wire::frames::{KEY, LEAVE, VIEW, VIEW_INFO};
use crate::wire::messages::{ViewInfo, encode};

/// Código evdev da tecla Esc, o que as janelas mandam.
const ESCAPE: u16 = 1;
pub(in crate::hub) const HOLD: Duration = Duration::from_secs(3);
/// Uma falha mais curta não chega a mostrar a contagem.
pub(in crate::hub) const QUIET: Duration = Duration::from_secs(10);
/// O tempo que a janela pedida tem para abrir: o mesmo que vale o endereço dela.
const OPENING: Duration = Duration::from_secs(30);
const HINT: &str = "Para sair da projeção, mantenha a tecla Esc premida durante 3 segundos.";

impl Hub {
    /// O pedido da janela diz a quem mostra se é uma projeção; o resto dele fica como veio.
    pub(in crate::hub) fn mark_projected(&self, node: &str, kind: u8, data: Vec<u8>) -> Vec<u8> {
        if kind != VIEW {
            return data;
        }
        let projected = self.projected.values().any(|owner| owner == node);
        let Ok(mut request) = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&data) else { return data };
        if projected {
            request.insert("projected".into(), true.into());
        } else if request.remove("projected").is_none() {
            return data;
        }
        encode(&request)
    }

    /// Ordem local de quem é mostrado: acaba a imagem e fecha a janela do outro, que larga o que
    /// tiver premido. O acordo fica como está.
    pub(in crate::hub) fn stop_shown_projected(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.showing.is_some() && peer.usage.shown_projected) else { return };
        (peer.showing, peer.usage.shown_projected) = (None, false);
        let error = "A projeção foi encerrada no outro computador.".into();
        peer.links.send(VIEW_INFO, encode(&ViewInfo { error, close: true, ..ViewInfo::default() }));
        peer.links.watch(peer.window.is_some());
        self.arrange();
        self.tell(false);
    }

    fn is_projected(&self, node: &str) -> bool {
        self.projected.values().any(|owner| owner == node)
    }

    /// A janela abriu sem ter o que mostrar. Numa projeção devolve-se o monitor e ela fecha-se:
    /// ficava a tapá-lo, com as bordas fechadas e sem a Esc.
    pub(in crate::hub) fn refuse_window(&mut self, node: &str, screen: &Screen, error: String) {
        let close = self.is_projected(node);
        if close {
            self.problems.network = format!("Não foi possível projetar o ecrã. {error}");
            self.unproject_node(node);
            // Esta é a janela que se esperava: a próxima não se fecha por causa dela.
            if let Some(peer) = self.peers.get_mut(node) {
                peer.viewer_cancelled = false;
            }
        }
        screen.send(VIEW_INFO, &encode(&ViewInfo { error, close, ..ViewInfo::default() }));
    }

    /// A janela da projeção acabou de abrir: diz logo como se sai dela.
    pub(in crate::hub) fn hint_exit(&self, node: &str, screen: &Screen) {
        if self.is_projected(node) {
            screen.send(VIEW_INFO, &encode(&ViewInfo { hint: HINT.into(), ..ViewInfo::default() }));
        }
    }

    /// Repara na Esc premida numa janela projetada; o gesto segue na mesma para o outro lado.
    pub(in crate::hub) fn watch_exit(&mut self, node: &str, kind: u8, data: &[u8]) {
        if !self.is_projected(node) {
            return;
        }
        self.pull_follows(node, kind, data);
        let Some(peer) = self.peers.get_mut(node) else { return };
        match (kind, data) {
            (KEY, &[high, low, down]) if u16::from_be_bytes([high, low]) == ESCAPE => {
                // Uma repetição do sistema não recomeça a contagem.
                peer.escape = (down != 0).then(|| peer.escape.unwrap_or_else(Instant::now));
            }
            (LEAVE, _) => peer.escape = None,
            _ => {}
        }
    }

    /// A cada segundo: a Esc mantida o tempo pedido, a janela que não chega, e a contagem à vista
    /// enquanto a ligação falta.
    pub(in crate::hub) fn exit_tick(&mut self) {
        let nodes: Vec<String> = self.projected.values().cloned().collect();
        for node in nodes {
            let Some(peer) = self.peers.get_mut(&node) else { continue };
            if peer.window.is_some() {
                peer.usage.windowless = None;
            } else if peer.usage.windowless.get_or_insert_with(Instant::now).elapsed() >= OPENING {
                peer.usage.windowless = None;
                self.problems.network = "A janela da projeção não abriu: o monitor voltou a ser deste computador.".into();
                self.unproject_node(&node);
                continue;
            }
            if peer.escape.is_some_and(|since| since.elapsed() >= HOLD) {
                peer.escape = None;
                self.unproject_node(&node);
                continue;
            }
            let Some((since, _)) = peer.dropped.filter(|(since, _)| since.elapsed() >= QUIET) else { continue };
            let left = GRACE.saturating_sub(since.elapsed()).as_secs().max(1);
            if let Some((_, screen)) = &peer.window {
                screen.send(VIEW_INFO, &encode(&ViewInfo { countdown: left as u32, ..ViewInfo::default() }));
            }
        }
    }
}
