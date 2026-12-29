//! Uma quebra curta não mata a janela aberta aqui: ela fica à espera e, voltando o nó a tempo, pede
//! a imagem outra vez. Passado o prazo fecha-se, e reabrir segue as regras de `restore`.
use std::time::Duration;

use tokio::time::Instant;

use super::{Hub, events::Event};
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, encode};

pub(super) const GRACE: Duration = Duration::from_secs(15);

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
            return;
        }
        let since = Instant::now();
        peer.dropped = Some(since);
        eprintln!("ligação perdida; a janela aberta espera {} s", GRACE.as_secs());
        let (events, node) = (self.events.clone(), node.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(GRACE).await;
            let _ = events.send(Event::GiveUp { node, since });
        });
    }

    /// O nó voltou a apresentar-se dentro do prazo.
    pub(super) fn resume(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.connected()) else { return };
        if peer.dropped.take().is_some() && peer.window.is_some() {
            // `lose` deixou de a contar: sem isto o canal podia trocar ou fechar a meio.
            peer.links.watch(true);
            eprintln!("ligação de volta; a janela pede a imagem outra vez");
            self.view_again(node);
        }
    }

    pub(super) fn give_up(&mut self, node: &str, since: Instant) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.dropped == Some(since)) else { return };
        peer.dropped = None;
        if let Some((_, screen)) = peer.window.take() {
            tell(&screen, "A ligação caiu. Feche esta janela e volte a abrir.");
        }
    }
}

fn tell(screen: &crate::screen::viewer::Screen, text: &str) {
    screen.send(VIEW_INFO, &encode(&ViewInfo { error: text.into(), ..ViewInfo::default() }));
}
