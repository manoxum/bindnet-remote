//! Repor o que estava aberto com um nó quando ele volta: o monitor extra e a janela do ecrã dele.
//! Cada computador guarda só o que ele próprio abriu; fechar à mão ou acabar a sessão apaga. Até
//! cinco minutos de falha volta sozinho; depois, só com «Repor a sessão» ligado no acordo do nó e perto (o backend
//! confirma-o e carimba a configuração). Só entre computadores.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Hub, Peer};

/// Até esta falha o que estava aberto volta sozinho, seja por onde for que o outro volte.
pub(super) const SOON: u64 = 300;
/// De quanto em quanto se anota que a sessão aberta continua viva.
const BEAT: u64 = 30;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Open {
    pub monitor: bool,
    pub view: bool,
    /// O monitor daqui que mostra o ecrã deste nó («Projetar neste monitor»); vazio, nenhum.
    pub project: String,
    /// A última vez (segundos desde 1970) em que isto esteve aberto com o outro ligado.
    pub seen: u64,
}

impl Open {
    fn any(&self) -> bool {
        self.monitor || self.view || !self.project.is_empty()
    }
}

#[derive(Default)]
pub struct Memory {
    path: PathBuf,
    open: BTreeMap<String, Open>,
}

impl Memory {
    pub fn load(dir: &Path) -> Memory {
        let path = dir.join("restore.json");
        let open = std::fs::read(&path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        Memory { path, open }
    }

    pub fn open(&self, node: &str) -> Open {
        self.open.get(node).cloned().unwrap_or_default()
    }

    pub fn note(&mut self, node: &str, change: impl FnOnce(&mut Open)) {
        let before = self.open(node);
        let mut now = before.clone();
        change(&mut now);
        if now == before {
            return;
        }
        if now.monitor && !before.monitor || now.view && !before.view || !now.project.is_empty() && now.project != before.project {
            now.seen = self::now();
        }
        if !now.any() {
            self.open.remove(node);
        } else {
            self.open.insert(node.into(), now);
        }
        // Primeiro à parte: um corte a meio não deixa o ficheiro a metade.
        let next = self.path.with_extension("new");
        let saved = std::fs::write(&next, serde_json::to_vec(&self.open).unwrap_or_default()).and_then(|()| std::fs::rename(&next, &self.path));
        if let Err(problem) = saved {
            eprintln!("a sessão aberta não ficou guardada: {problem}");
        }
    }
}

/// Do que ficou anotado, o que o acordo ainda permite e não está já aberto.
fn pending(peer: &Peer, open: Open) -> Open {
    let controllable = peer.node.screen && peer.node.is_mine_to_control();
    Open {
        monitor: open.monitor && peer.node.shows_mine() && peer.showing.is_none(),
        view: open.view && controllable && peer.window.is_none(),
        project: if controllable && peer.window.is_none() { open.project } else { String::new() },
        seen: open.seen,
    }
}

impl Hub {
    /// Anota que o que está aberto continua com o outro ligado: daqui conta-se a falha.
    pub fn beat(&mut self) {
        let live: Vec<String> = self.peers.iter().filter(|(_, peer)| peer.connected() && !peer.lost).map(|(id, _)| id.clone()).collect();
        for id in live {
            let (open, at) = (self.restore.open(&id), now());
            if open.any() && at.saturating_sub(open.seen) >= BEAT {
                self.restore.note(&id, |open| open.seen = at);
            }
        }
    }

    /// O nó acabou de voltar e a sessão continua. Com uma falha curta, o que estava aberto volta
    /// sozinho; passada ela, só com «Repor a sessão» ligado e se o backend disser que está perto.
    pub fn reopen(&mut self, node: &str) {
        let open = self.restore.open(node);
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.lost && peer.connected()) else { return };
        peer.lost = false;
        let soon = now().saturating_sub(open.seen) <= SOON;
        // Um celular não é um computador de confiança: abre-se à mão.
        let open = pending(peer, open);
        let wanted = !peer.node.mobile && open.any();
        peer.awaiting_pin = wanted && !soon && peer.node.restore;
        self.tell(false);
        if wanted && soon {
            self.bring_back(node, open);
        }
    }

    /// O outro computador conferiu o PIN: reabre-se, uma só vez.
    pub fn restore_approved(&mut self, node: &str) {
        let open = self.restore.open(node);
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.connected()) else { return };
        if !std::mem::take(&mut peer.awaiting_pin) {
            return;
        }
        let open = pending(peer, open);
        self.bring_back(node, open);
    }

    fn bring_back(&mut self, node: &str, open: Open) {
        if open.monitor {
            self.offer_monitor(node);
        }
        if open.view {
            self.show(node);
        }
        // Só se o monitor continuar deste computador e livre: um nome que já não existe, ou já
        // dado a outro nó entretanto, não se força.
        if !open.project.is_empty() && self.monitors.iter().any(|found| found.name == open.project) && !self.projected.contains_key(&open.project) {
            self.project_monitor(node, &open.project);
        }
    }
}
