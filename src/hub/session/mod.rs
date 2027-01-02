//! Voltar a perguntar ao retomar uma sessão (ver docs/SoT/remote-control.md). Quem decide é
//! o computador visitado; o PIN ou a senha conferem-se no backend dele.
use std::net::{IpAddr, SocketAddr};
use std::sync::LazyLock;

use serde::Deserialize;

use super::Hub;
use crate::ipc::{Config, Tell, tell};
use crate::link::Link;
use crate::wire::frames::{
    BUTTON, CARRY, CLIPBOARD, CLIPBOARD_REQUEST, ENTER, HELD, KEY, MOTION, POINTER, SCROLL, SHOW_MONITOR, SPEAKER, TEXT, UAC_ANSWER, UAC_GESTURE, UNLOCK,
    UNLOCKED, VIEW, WINDOW_OPEN, WINDOW_RESIZE,
};

mod clock;
mod locks;
mod rule;

pub use locks::Locks;

/// Muda a cada arranque deste agente: quem é visitado distingue uma falha de um recomeço.
pub static BOOT: LazyLock<String> = LazyLock::new(|| {
    let mut raw = [0u8; 8];
    // Sem números aleatórios fica vazio: o outro lado pergunta a cada queda.
    getrandom::fill(&mut raw).map(|()| raw.iter().map(|byte| format!("{byte:02x}")).collect()).unwrap_or_default()
});

pub struct Sessions {
    pub locks: Locks,
    /// A última lista do painel, para a voltar a aplicar quando um nó tranca ou abre.
    last: Option<Config>,
}

impl Default for Sessions {
    fn default() -> Sessions {
        Sessions { locks: Locks::new(clock::wall()), last: None }
    }
}

#[derive(Deserialize)]
struct Proof {
    entry: String,
    proof: String,
}

fn uses_mine(kind: u8) -> bool {
    let input = [ENTER, MOTION, POINTER, BUTTON, KEY, SCROLL, TEXT, HELD, UAC_GESTURE, UAC_ANSWER];
    let rest = [VIEW, SHOW_MONITOR, WINDOW_OPEN, WINDOW_RESIZE, SPEAKER, CLIPBOARD, CLIPBOARD_REQUEST, CARRY];
    input.contains(&kind) || rest.contains(&kind)
}

/// Um endereço da casa; na dúvida, não.
pub(super) fn local(remote: &str) -> bool {
    let address = remote.parse::<SocketAddr>().map(|socket| socket.ip()).or_else(|_| remote.parse::<IpAddr>());
    match address.map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => false,
    }
}

pub(super) fn near(link: &Link) -> bool {
    matches!(link.medium.kind, "usb" | "bluetooth") || link.medium.kind == "network" && local(&link.remote)
}

impl Hub {
    /// A lista do painel, já sem o que os trancados não podem; devolve os que trancaram agora.
    pub(super) fn gate_config(&mut self, config: &mut Config) -> Vec<String> {
        self.session.last = config.nodes.iter().any(|node| node.session.is_some()).then(|| config.clone());
        self.session.locks.restrict(&mut config.nodes, clock::wall())
    }

    /// Acabou de trancar: o que estava aberto para ele acaba já.
    pub(super) fn shut(&mut self, nodes: &[String]) {
        for id in nodes {
            let Some(peer) = self.peers.get_mut(id) else { continue };
            (peer.offered, peer.monitor, peer.unsent, peer.windowed, peer.showing) = (false, false, false, false, None);
            peer.links.watch(peer.window.is_some());
            self.let_go(id);
            self.end_window(id);
        }
    }

    fn reapply(&mut self) {
        if let Some(config) = self.session.last.clone() {
            self.configure(config);
        }
    }

    /// O nó apresentou-se (ou continua cá).
    pub(super) fn session_present(&mut self, node: &str) {
        let Some(greeting) = self.peers.get(node).and_then(|peer| peer.greeting.as_ref()) else { return };
        if self.session.locks.present(node, &greeting.boot, clock::awake(), clock::wall()) {
            self.reapply();
        }
    }

    pub(super) fn session_tick(&mut self) {
        let here: Vec<String> = self.peers.iter().filter(|(_, peer)| peer.connected()).map(|(id, _)| id.clone()).collect();
        for node in here {
            self.session_present(&node);
        }
        if self.session.locks.overdue(clock::wall()) {
            self.reapply();
        }
    }

    /// O que fica aqui: a prova de um trancado, e tudo o que ele pede deste computador.
    pub(super) fn session_takes(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        if kind == UNLOCK {
            self.proof_arrived(node, data);
            return true;
        }
        self.session.locks.held(node) && uses_mine(kind)
    }

    /// Chegou o PIN ou a senha, como prova: quem a confere é o backend deste computador.
    fn proof_arrived(&mut self, node: &str, data: &[u8]) {
        let Ok(typed) = serde_json::from_slice::<Proof>(data) else { return };
        let hex = typed.proof.len() == 64 && typed.proof.bytes().all(|byte| byte.is_ascii_hexdigit());
        let Some(peer) = self.peers.get(node) else { return };
        if !hex || !self.session.locks.takes_proof(node, &typed.entry, clock::awake()) {
            return;
        }
        // O PIN só vale de perto: basta um canal de fora para contar como longe.
        let links = peer.links.links();
        let near = !links.is_empty() && links.iter().all(|link| near(link));
        let medium = if near { links[0].medium.kind } else { "far" };
        tell(&Tell::Unlock { node, entry: &typed.entry, proof: &typed.proof, medium });
    }

    /// O que o backend respondeu à prova, num byte, como o celular responde.
    pub(super) fn proof_answered(&mut self, node: &str, result: u8) {
        if let Some(peer) = self.peers.get(node).filter(|_| result <= 4) {
            peer.links.send(UNLOCKED, vec![result]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_home_addresses_are_near() {
        assert!(local("192.168.1.4:5000") && local("10.91.0.2") && local("[fe80::1]:9"));
        assert!(!local("8.8.8.8:1") && !local("") && !local("gateway"));
    }
}
