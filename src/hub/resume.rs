//! Uma quebra não mata logo a janela aberta aqui: ela espera cinco minutos e, voltando o nó, pede a
//! imagem outra vez. Depois de este programa reiniciar, reabrir segue as regras de `restore`.
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use super::restore::SOON;
use super::{Hub, Peer, events::Event};
use crate::wire::frames::{AWAY, VIEW_INFO};
use crate::wire::messages::{ViewInfo, encode};

pub(super) const GRACE: Duration = Duration::from_secs(SOON);
/// Durante quanto tempo um aviso de atualização explica a falta do outro.
const UPDATING: Duration = Duration::from_secs(600);

/// Onde o instalador diz que vai atualizar, antes de fechar os programas (ver `installer/announce`).
fn marker() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default()).join("Bindnet").join("updating")
    } else if cfg!(target_os = "macos") {
        "/var/run/bindnet-updating".into()
    } else {
        "/run/bindnet-updating".into()
    }
}

/// Um instalador está a trocar este programa.
#[cfg(windows)]
pub fn updating() -> bool {
    let written = std::fs::metadata(marker()).and_then(|file| file.modified());
    written.is_ok_and(|at| at.elapsed().unwrap_or_default() < UPDATING)
}

/// Porque é que não se chega ao outro, dito a quem tenta abrir o ecrã dele.
pub(super) fn absent(peer: &Peer) -> &'static str {
    if peer.away.is_some_and(|at| at.elapsed() < UPDATING) {
        "O outro computador está a atualizar o Bindnet. Feche esta janela e volte a tentar dentro de instantes."
    } else {
        "Sem ligação ao outro computador: pode estar desligado, sem rede ou a atualizar o Bindnet. Feche esta janela e volte a tentar."
    }
}

impl Hub {
    /// Caiu o último canal. Perder o acordo não passa por aqui: chama `lose` e não espera nada.
    pub(in crate::hub) fn drop_out(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        // Antes de guardar a janela: ela fica aberta, e o pedido que mostrava já não vale.
        peer.view_gone(false);
        peer.bolt_gone();
        let since = peer.dropped;
        let waits = !peer.frameless && !peer.node.mobile && peer.by_adb().is_none();
        let kept = peer.window.take_if(|_| waits);
        self.lose(node);
        let (Some(window), Some(peer)) = (kept, self.peers.get_mut(node)) else { return };
        tell(
            &window.1,
            if peer.away.is_some() {
                "O outro computador está a atualizar o Bindnet; a janela volta sozinha."
            } else {
                "A ligação caiu; a voltar a ligar…"
            },
        );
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
        self.unproject_lost(node);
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
            self.unproject_lost(node);
            return;
        }
        if peer.window.is_some() {
            // `lose` deixou de a contar: sem isto o canal podia trocar ou fechar a meio.
            peer.links.watch(true);
            eprintln!("ligação de volta; a janela pede a imagem outra vez");
            self.view_again(node);
        }
    }

    /// Um instalador aqui anunciou-se depois de este agente arrancar: avisa os outros, uma vez.
    pub(super) fn announce_update(&mut self) {
        let written = std::fs::metadata(marker()).and_then(|file| file.modified()).ok();
        if !written.is_some_and(|at| at > self.started && Some(at) != self.announced) {
            return;
        }
        self.announced = written;
        #[cfg(all(windows, not(test)))]
        crate::handover::prepare();
        for peer in self.peers.values() {
            if peer.greeting.as_ref().is_some_and(|greeting| greeting.can.away) {
                peer.links.send(AWAY, vec![]);
            }
        }
    }

    /// Acabada a sessão, a janela à espera fecha-se e o visor deixa de voltar sozinho.
    pub(super) fn end_views(&mut self) {
        let mut ended = vec![];
        for (id, peer) in &mut self.peers {
            if peer.node.screen && peer.node.is_mine_to_control() {
                continue;
            }
            self.restore.note(id, |open| {
                open.view = false;
                open.project = String::new();
            });
            ended.push(id.clone());
            // A janela de um monitor deste computador vale pelo acordo do outro sentido.
            if !(peer.unseated.guest_window && peer.node.uses_mine()) && peer.dropped.take().is_some() {
                peer.window = None;
            }
        }
        // O acordo que a projeção usa acabou: a janela fecha-se mesmo que outro (o ecrã externo) siga.
        for id in ended {
            self.unproject_node(&id);
        }
    }
}

fn tell(screen: &crate::screen::viewer::Screen, text: &str) {
    screen.send(VIEW_INFO, &encode(&ViewInfo { error: text.into(), ..ViewInfo::default() }));
}
