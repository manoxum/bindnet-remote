//! Repor o que estava aberto com um nó quando ele volta: o monitor extra e a janela do ecrã dele.
//! Cada computador guarda só o que ele próprio abriu; fechar à mão apaga. Ao repor valem as mesmas
//! permissões de sempre, e nada vai pela rede que um clique não levasse.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Hub;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Open {
    pub monitor: bool,
    pub view: bool,
}

#[derive(Default)]
pub struct Memory {
    path: PathBuf,
    /// Ligado no painel. Desligado continua a anotar, para valer logo que se ligue.
    pub on: bool,
    open: BTreeMap<String, Open>,
}

impl Memory {
    pub fn load(dir: &Path) -> Memory {
        let path = dir.join("restore.json");
        let open = std::fs::read(&path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        Memory { path, on: false, open }
    }

    pub fn note(&mut self, node: &str, change: impl FnOnce(&mut Open)) {
        let before = self.open.get(node).copied().unwrap_or_default();
        let mut now = before;
        change(&mut now);
        if now == before {
            return;
        }
        if now == Open::default() {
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

impl Hub {
    /// O nó acabou de voltar: reabre o que estava aberto e o acordo ainda permite.
    pub fn reopen(&mut self, node: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.lost && peer.connected()) else { return };
        peer.lost = false;
        let Some(open) = self.restore.open.get(node).copied().filter(|_| self.restore.on) else { return };
        let monitor = open.monitor && peer.node.shows_mine() && peer.showing.is_none();
        let view = open.view && peer.window.is_none();
        if monitor {
            self.offer_monitor(node);
        }
        if view {
            self.show(node);
        }
    }
}
