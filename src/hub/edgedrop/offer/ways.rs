//! Por onde o que este rato leva pode seguir, visto de onde ele anda: só a grelha daqui o sabe, e o
//! computador onde a referência está precisa disso para mostrar as portas.
use crate::hub::Hub;
use crate::hub::edgedrop::frame::ways_message;
use crate::hub::pilot::Way;
use crate::wire::frames::{CARRY, Side};

use super::window::Load;

impl Hub {
    /// Diz ao computador onde a referência acabou de chegar que portas tem à volta.
    pub(super) fn send_ways(&mut self) {
        let Some(offer) = self.carry.offer.as_ref().filter(|offer| offer.shown && offer.carried) else { return };
        let knows = self.peers.get(&offer.node).is_some_and(|peer| peer.greeting.as_ref().is_some_and(|greeting| greeting.can.ways));
        if !knows {
            return;
        }
        let window = matches!(offer.load, Load::Window(..));
        let name = |way: &Way| -> Option<String> {
            match way {
                Way::Home(shown) => Some(shown.as_ref().and_then(|node| self.peers.get(node)).map_or(&self.name, |peer| &peer.node.name).clone()),
                // Uma janela só volta para casa; não segue para um terceiro.
                Way::Node(node) => self.peers.get(node).filter(|_| !window && self.takes_onwards(node)).map(|peer| peer.node.name.clone()),
            }
        };
        let (screen, ways) = self.pilot.ways(&self.peers);
        let found: Vec<(Side, String)> = ways.iter().filter_map(|(side, way)| Some((*side, name(way)?))).collect();
        let (node, data) = (offer.node.clone(), ways_message(offer.batch, screen, &found));
        if let Some(peer) = self.peers.get_mut(&node) {
            // Pelo caminho dos gestos, atrás da referência.
            peer.drive(CARRY, data);
        }
    }

    /// Esse computador recebe o que lá chegue levado por este rato.
    pub(in crate::hub::edgedrop) fn takes_onwards(&self, node: &str) -> bool {
        self.peers.get(node).is_some_and(|peer| peer.node.is_mine_to_control() && peer.takes_ghost() && peer.accepts_files())
    }
}
