//! Uma quebra não mata logo a janela aberta aqui: ela espera cinco minutos e, voltando o nó, pede a
//! imagem outra vez. Depois de este programa reiniciar, reabrir segue as regras de `restore`.
use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use super::restore::SOON;
use super::{Hub, events::Event};
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, encode};

pub(super) const GRACE: Duration = Duration::from_secs(SOON);

impl Hub {
    /// Caiu o último canal. Perder o acordo não passa por aqui: chama `lose` e não espera nada.
    pub(super) fn drop_out(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        let since = peer.dropped;
        let waits = !peer.frameless && !peer.node.mobile && peer.by_adb().is_none();
        let kept = peer.window.take_if(|_| waits);
        self.lose(node);
        let (Some(window), Some(peer)) = (kept, self.peers.get_mut(node)) else { return };
        tell(&window.1, "A ligação caiu; a voltar a ligar…");
        peer.window = Some(window);
        // Um segundo canal a cair não alarga o prazo.
        if since.is_some() {
            peer.dropped = since;
            return;
        }
        let since = (Instant::now(), SystemTime::now());
        peer.dropped = Some(since);
        eprintln!("ligação perdida; a janela aberta espera {} s", GRACE.as_secs());
        let (events, node) = (self.events.clone(), node.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(GRACE).await;
            let _ = events.send(Event::GiveUp { node, since: since.0 });
        });
    }

    pub(super) fn give_up(&mut self, node: &str, since: Instant) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.dropped.is_some_and(|(at, _)| at == since)) else { return };
        peer.dropped = None;
        if let Some((_, screen)) = peer.window.take() {
            tell(&screen, "A ligação caiu há mais de cinco minutos. Feche esta janela e volte a abrir.");
        }
    }

    /// O nó voltou a apresentar-se.
    pub(super) fn resume(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.connected()) else { return };
        let Some((_, at)) = peer.dropped.take() else { return };
        // O relógio do prazo pára com o computador suspenso: confere-se também a hora.
        if at.elapsed().unwrap_or_default() > GRACE {
            if let Some((_, screen)) = peer.window.take() {
                tell(&screen, "A ligação caiu há mais de cinco minutos. Feche esta janela e volte a abrir.");
            }
            return;
        }
        if peer.window.is_some() {
            // `lose` deixou de a contar: sem isto o canal podia trocar ou fechar a meio.
            peer.links.watch(true);
            eprintln!("ligação de volta; a janela pede a imagem outra vez");
            self.view_again(node);
        }
    }

    /// Acabada a sessão, a janela à espera fecha-se e o visor deixa de voltar sozinho.
    pub(super) fn end_views(&mut self) {
        for (id, peer) in &mut self.peers {
            if peer.node.screen && peer.node.is_mine_to_control() {
                continue;
            }
            self.restore.note(id, |open| open.view = false);
            // A janela de um monitor deste computador vale pelo acordo do outro sentido.
            if !(peer.unseated.guest_window && peer.node.uses_mine()) && peer.dropped.take().is_some() {
                peer.window = None;
            }
        }
    }
}

fn tell(screen: &crate::screen::viewer::Screen, text: &str) {
    screen.send(VIEW_INFO, &encode(&ViewInfo { error: text.into(), ..ViewInfo::default() }));
}
