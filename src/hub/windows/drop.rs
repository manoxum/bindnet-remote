//! Um ficheiro largado numa janela aberta aqui segue para o nó dela pelo envio de sempre. É um envio
//! explícito: do outro lado cai na caixa de entrada, onde a pessoa o aceita.
use std::sync::atomic::{AtomicU64, Ordering};

use crate::bulk::Sender;
use crate::hub::{Hub, peer::Task};
use crate::screen::viewer::{DROP_KEY, DROP_SENT, Dropped, Screen};

impl Hub {
    /// A janela abriu: recebe o segredo com que entrega ficheiros. Um celular não os recebe assim.
    pub(super) fn allow_drop(&mut self, node: &str, window: u64) {
        let Some(peer) = self.peers.get(node).filter(|peer| !peer.node.mobile) else { return };
        let Some((_, screen)) = peer.window.as_ref().filter(|(id, _)| *id == window) else { return };
        if let Ok(secret) = self.viewer.allow_drop(node, window, self.dir.join("remote-drop")) {
            screen.send(DROP_KEY, secret.as_bytes());
        }
    }

    pub(super) fn dropped(&mut self, dropped: Dropped) {
        let Dropped { node, window, name, file, answer } = dropped;
        let open = |peer: &&mut crate::hub::Peer| peer.connected() && !peer.node.mobile && peer.window.as_ref().is_some_and(|(id, _)| *id == window);
        let Some(peer) = self.peers.get_mut(&node).filter(open) else {
            let _ = answer.send(Err("o outro nó não está ligado".into()));
            return;
        };
        let (sender, screen) = (peer.sender.clone(), peer.window.as_ref().map(|(_, screen)| screen.clone()));
        let work = async move {
            let _ = answer.send(send(&sender, &file.0, &name, screen).await);
        };
        peer.sending.insert(format!("drop-{window}"), Task::spawn(work));
    }
}

async fn send(sender: &Sender, path: &std::path::Path, name: &str, screen: Option<Screen>) -> Result<(), String> {
    let unreadable = |_| "não foi possível ler o ficheiro".to_string();
    let mut file = tokio::fs::File::open(path).await.map_err(unreadable)?;
    let size = file.metadata().await.map_err(unreadable)?.len();
    let last = AtomicU64::new(0);
    let moved = |sent: u64| {
        let percent = sent * 100 / size.max(1);
        if last.swap(percent, Ordering::Relaxed) != percent
            && let Some(screen) = &screen
        {
            screen.send(DROP_SENT, &[percent as u8]);
        }
    };
    sender.send(&mut file, name, size, moved).await.map_err(|problem| format!("{problem:#}"))
}
