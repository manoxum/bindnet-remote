//! «Maximizar», «Ecrã inteiro» e «Restaurar»: quem estende um ecrã pede-o, e o computador que lhe
//! serve de monitor aplica-o só à janela desse monitor.
use std::time::Duration;

use tokio::time::Instant;

use crate::hub::Hub;
use crate::screen::viewer::{STATES, WINDOW_STATE, place};
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, encode};

/// Um pedido por segundo, o mais.
const PACE: Duration = Duration::from_secs(1);

impl Hub {
    /// O botão daqui: só vai a quem é o nosso monitor e disse que sabe.
    pub(in crate::hub) fn ask_window_state(&mut self, node: &str, state: &str) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.takes_window_state()) else { return };
        if STATES.contains(&state) {
            peer.links.send(VIEW_INFO, encode(&ViewInfo { window: state.into(), ..ViewInfo::default() }));
        }
    }

    /// Chegou o pedido: só para o monitor extra aberto aqui a pedido desse nó, nunca para outra janela.
    pub(in crate::hub) fn apply_window_state(&mut self, node: &str, asked: &str) {
        let Some(state) = STATES.into_iter().find(|state| *state == asked) else { return };
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.unseated.guest_window && !peer.frameless) else { return };
        let Some((_, window)) = &peer.window else { return };
        if peer.stated.is_some_and(|at| at.elapsed() < PACE) {
            return;
        }
        let mut secret = [0; 8];
        if getrandom::fill(&mut secret).is_err() {
            return;
        }
        peer.stated = Some(Instant::now());
        let title = format!("bindnet-{:016x}", u64::from_le_bytes(secret));
        window.send(WINDOW_STATE, title.as_bytes());
        place(title, state);
    }
}

impl crate::hub::Peer {
    /// É um monitor deste computador e sabe mudar o estado da janela.
    pub(in crate::hub) fn takes_window_state(&self) -> bool {
        self.offered && self.connected() && self.greeting.as_ref().is_some_and(|greeting| greeting.can.window_state)
    }
}

/// O estado pedido por um `VIEW_INFO`, quando é disso que se trata.
pub(in crate::hub) fn window_asked(data: &[u8]) -> Option<String> {
    Some(serde_json::from_slice::<ViewInfo>(data).ok()?.window).filter(|state| !state.is_empty())
}
