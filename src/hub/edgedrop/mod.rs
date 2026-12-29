//! Largar ficheiros na borda: que nó os recebe de cada lado, a faixa, e o envio do que lá se larga.
//! Quem arrasta segue a regra das janelas (`Dragger`): o arrasto de um nó nunca vai para um terceiro.
use super::{Event, Hub, Peer};
use crate::appwindow::drag::Dragger;
use crate::dropzone::{self, Zone};
use crate::wire::frames::Side;

impl Peer {
    /// Ligado, computador, e disse que guarda o que se larga na borda.
    pub(super) fn takes_drops(&self) -> bool {
        self.connected() && !self.node.mobile && self.greeting.as_ref().is_some_and(|greeting| greeting.can.drops)
    }
}

impl Hub {
    /// Os nós para lá de cada borda que os recebem. Só os que este computador controla: o destino
    /// só aceita o que vem de quem o controla.
    fn drop_sides(&self) -> Vec<(Side, String)> {
        let mut sides = self.pilot.neighbours(&self.peers);
        sides.retain(|(_, node)| self.peers[node].takes_drops());
        sides
    }

    pub(super) fn aim_drops(&self) {
        dropzone::aim(self.drop_sides().into_iter().map(|(side, _)| side));
    }

    /// O rato saiu por uma borda: se lá há quem receba, pergunta-se se levava um botão premido.
    pub(super) fn probe_edge(&self, side: Side) {
        if self.drop_sides().iter().any(|(at, _)| *at == side) {
            dropzone::ask(side);
        }
    }

    /// Um botão premido junto à borda: o rato fica cá e a faixa diz para onde vai o que se largar.
    pub(super) fn edge_held(&mut self, side: Side) {
        let dragger = Dragger::of(false, &self.hands());
        let found = self.drop_sides().into_iter().find(|(at, node)| *at == side && dragger.allows(node));
        let Some((_, node)) = found else { return dropzone::dismiss() };
        let before = self.pilot.target();
        self.pilot.abort(&mut self.peers);
        if before.is_some() {
            self.crossed(before, None);
        }
        let peer = &self.peers[&node];
        let (name, accepts) = (&peer.node.name, peer.node.clipboard_files);
        let text = if accepts {
            format!("Largar aqui para enviar para {name}")
        } else {
            format!("Para enviar para {name}, ligue «Copiar e colar ficheiros» nos dois computadores")
        };
        let dropped = dropzone::show(Zone { side, text, accepts });
        let events = self.events.clone();
        tokio::spawn(async move {
            let paths = dropped.await;
            if !paths.is_empty() {
                let _ = events.send(Event::Thrown { node, paths });
            }
        });
    }
}
