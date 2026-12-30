//! Repor o que estava aberto com um nó quando ele volta: o monitor extra e a janela do ecrã dele.
//! Cada computador guarda só o que ele próprio abriu; fechar à mão ou acabar a sessão apaga. Enquanto
//! a sessão durar, volta sozinho; com o interruptor ligado pede-se primeiro o PIN ou a senha do outro
//! computador, que é quem os confere. Aqui só chega um carimbo novo quando ele aceitou. Só entre
//! computadores.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Hub, Peer};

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

    pub fn open(&self, node: &str) -> Open {
        self.open.get(node).copied().unwrap_or_default()
    }

    pub fn note(&mut self, node: &str, change: impl FnOnce(&mut Open)) {
        let before = self.open(node);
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

/// Do que ficou anotado, o que o acordo ainda permite e não está já aberto.
fn pending(peer: &Peer, open: Open) -> Open {
    Open {
        monitor: open.monitor && peer.node.shows_mine() && peer.showing.is_none(),
        view: open.view && peer.node.screen && peer.node.is_mine_to_control() && peer.window.is_none(),
    }
}

impl Hub {
    /// O interruptor do painel; desligado, nada fica à espera.
    pub fn restore_switch(&mut self, on: bool) {
        self.restore.on = on;
        self.peers.values_mut().for_each(|peer| peer.awaiting_pin &= on);
    }

    /// O nó acabou de voltar e a sessão continua: o que este computador tinha aberto volta
    /// sozinho. Com o interruptor ligado, só depois do PIN.
    pub fn reopen(&mut self, node: &str) {
        let open = self.restore.open(node);
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.lost && peer.connected()) else { return };
        peer.lost = false;
        // Um celular não é um computador de confiança com PIN daqui: abre-se à mão.
        let open = pending(peer, open);
        let wanted = !peer.node.mobile && open != Open::default();
        peer.awaiting_pin = wanted && self.restore.on;
        self.tell(false);
        if wanted && !self.restore.on {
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
    }
}
