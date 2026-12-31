//! A cadeia A → B → C: B controla ou vê C numa janela e A usa B. O que se copia em C tem de chegar
//! a A, e o que A traz tem de seguir para C, mesmo sem a janela perder ou ganhar o foco.
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::{Hub, Peer};
use crate::wire::frames::{BUTTON, CLIPBOARD, CLIPBOARD_REQUEST, KEY};

mod news;
mod owed;

/// C cala-se se nada mudou: depois disto responde-se com o que há. Ainda cabe nos 5 s de um nó antigo.
pub(in crate::hub) const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(600) } else { Duration::from_secs(3) };

/// O estado de um nó na cadeia, como origem (a janela dele aberta aqui) e como quem pede.
#[derive(Default)]
pub struct Relay {
    /// A janela dele com o foco, pelo número: uma janela nova não o herda.
    focused: Option<u64>,
    /// A que o perdeu há pouco, e quando: a ferramenta de captura leva o foco antes de copiar.
    left: Option<(u64, tokio::time::Instant)>,
    /// Os nós que pediram o copiado aqui e esperam pelo deste.
    pub(in crate::hub) owed: Vec<String>,
    pub(in crate::hub) since: Option<Instant>,
    /// A janela em que se lhe pediu: fechada ou trocada, ninguém espera mais.
    asked_in: Option<u64>,
    /// Como quem pede: está-se a ler o que se lhe vai responder.
    reading: bool,
    /// Chegou coisa mais nova enquanto se lia.
    again: bool,
    /// O que se está a ler já vai tarde: ele pode recusá-lo.
    late: bool,
}

impl Relay {
    /// O que a janela manda diz se tem o foco: um clique ou uma tecla também o provam.
    pub fn window(&mut self, kind: u8, window: Option<u64>) {
        match kind {
            CLIPBOARD | KEY | BUTTON => self.focused = window,
            CLIPBOARD_REQUEST => self.left = self.focused.take().map(|window| (window, tokio::time::Instant::now())),
            _ => {}
        }
    }
}

fn window_of(peer: &Peer) -> Option<u64> {
    peer.window.as_ref().map(|(id, _)| *id)
}

/// Uma janela que se está a usar: com o foco, ou que o perdeu há menos disto. Esquecida ao fundo,
/// não leva o que se copia noutro lado.
const IN_USE: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) fn in_use(peer: &Peer) -> bool {
    let relay = &peer.clip.relay;
    let Some(window) = window_of(peer) else { return false };
    relay.focused == Some(window) || relay.left.is_some_and(|(id, when)| id == window && when.elapsed() < IN_USE)
}

impl Hub {
    /// As janelas com o foco, menos a do próprio nó e as de um nó fechado por PIN.
    fn watched(&self, except: &str) -> Vec<String> {
        let fits = |(id, peer): &(&String, &Peer)| {
            let focused = peer.clip.relay.focused.is_some() && peer.clip.relay.focused == window_of(peer);
            id.as_str() != except && focused && !peer.gated() && peer.node.syncs() && !peer.node.mobile && peer.connected()
        };
        self.peers.iter().filter(fits).map(|(id, _)| id.clone()).collect()
    }

    /// O nó perdeu-se: nem espera resposta, nem a deve.
    pub(in crate::hub) fn forget_relay(&mut self, node: &str) {
        self.paid(node);
        if let Some(peer) = self.peers.get_mut(node) {
            peer.clip.relay = Relay { focused: peer.clip.relay.focused, ..Relay::default() };
        }
    }

    /// Mandou-se alguma coisa a este nó: já teve a sua resposta.
    pub(in crate::hub) fn paid(&mut self, node: &str) {
        self.peers.values_mut().for_each(|peer| peer.clip.relay.owed.retain(|id| id != node));
    }
}
