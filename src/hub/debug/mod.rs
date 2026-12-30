//! Ligar e desligar a depuração (adb) de um celular que o permite. Ligar só vale pela rede local ou
//! pelo cabo, nunca pela internet nem por um túnel; o celular confere o mesmo e pergunta à pessoa.
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::Hub;
use super::peer::Peer;
use crate::ipc::Node;
use crate::wire::frames::{DEBUG_SET, ENTER};
use crate::wire::messages::encode;

mod near;
use near::near;
#[cfg(test)]
pub use near::near as is_near;
#[cfg(test)]
pub use near::tunnel;

/// O celular responde em 30 segundos; mais do que isto é não ter respondido.
const PATIENCE: Duration = Duration::from_secs(35);

/// O pedido do painel; `at` é o instante dele e serve de número.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct DebugAsk {
    pub at: u64,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DebugStatus {
    pub on: bool,
    pub state: &'static str,
}

pub struct Asked {
    ask: DebugAsk,
    state: &'static str,
    since: Instant,
}

#[derive(Serialize)]
struct Request {
    id: u64,
    on: bool,
}

#[derive(Deserialize)]
struct Answer {
    id: u64,
    result: String,
}

/// Um pedido novo num nó que já cá estava; um nó acabado de chegar não age.
pub(super) fn fresh(before: &Node, after: &Node) -> bool {
    after.debug_ask.is_some_and(|ask| ask.at > before.debug_ask.map_or(0, |old| old.at))
}

/// O que o celular diz da depuração; `None` se não se pode pedir daqui.
fn announced(peer: &Peer) -> Option<bool> {
    let adb = &peer.greeting.as_ref()?.adb;
    (peer.node.mobile && peer.node.is_mine_to_control() && !adb.is_empty()).then(|| adb == "on")
}

pub(super) fn request(peer: &mut Peer) -> bool {
    let (Some(ask), Some(_)) = (peer.node.debug_ask, announced(peer)) else { return false };
    let data = encode(&Request { id: ask.at, on: ask.on });
    let sent = if ask.on {
        // Por um canal de perto escolhido aqui: o controle pode estar a ir por outro.
        let links = peer.links.links();
        let close = links.iter().filter(|link| near(link) && peer.links.admits(ENTER, &[], link.medium.kind));
        close.min_by_key(|link| link.medium.kind != "usb").map(|link| link.send(DEBUG_SET, data)).is_some()
    } else {
        peer.links.send(DEBUG_SET, data)
    };
    peer.debug = Some(Asked { ask, state: if sent { "asking" } else { "unavailable" }, since: Instant::now() });
    true
}

pub(super) fn answer(peer: &mut Peer, data: &[u8]) -> bool {
    let (Ok(answer), Some(_)) = (serde_json::from_slice::<Answer>(data), announced(peer)) else { return false };
    let known = ["done", "asking", "refused", "expired", "unavailable"].into_iter().find(|name| *name == answer.result);
    let (Some(state), Some(asked)) = (known, peer.debug.as_mut().filter(|asked| asked.ask.at == answer.id)) else { return false };
    asked.state = state;
    true
}

pub(super) fn status(peer: &Peer) -> Option<DebugStatus> {
    let on = announced(peer)?;
    let state = match &peer.debug {
        // Já está como se pediu: não há nada a dizer.
        Some(asked) if asked.ask.on != on => {
            if asked.state == "asking" && asked.since.elapsed() > PATIENCE {
                "expired"
            } else {
                asked.state
            }
        }
        _ => "",
    };
    Some(DebugStatus { on, state })
}

impl Hub {
    pub(super) fn ask_debug(&mut self, node: &str) {
        if self.peers.get_mut(node).is_some_and(request) {
            self.tell(false);
        }
    }

    pub(super) fn debug_answered(&mut self, node: &str, data: &[u8]) {
        if self.peers.get_mut(node).is_some_and(|peer| answer(peer, data)) {
            self.tell(false);
        }
    }
}
