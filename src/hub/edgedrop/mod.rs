//! Largar ficheiros na borda: que nó os recebe de cada lado, a faixa, e o envio do que lá se larga.
//! Quem arrasta segue a regra das janelas (`Dragger`): o arrasto de um nó nunca vai para um terceiro.
//! Levado até à borda, o arrasto continua no outro ecrã: `out` é o lado de quem o leva, `into` o de
//! quem o recebe.
use tokio::time::Instant;

use super::{Event, Hub, Peer};
use crate::appwindow::drag::Dragger;
use crate::dropzone::{self, Given, Zone};
use crate::wire::frames::Side;

mod into;
mod out;
mod press;

pub use out::gesture_of;

/// O arrasto que está a sair daqui e o que está a chegar.
#[derive(Default)]
pub struct Carry {
    out: Option<out::Out>,
    into: Option<into::Into>,
    dead: into::Dead,
    /// Quando fechou a última faixa em que nada entrou.
    unused: Option<Instant>,
}

impl Peer {
    /// Ligado, computador, e disse que guarda o que se larga na borda.
    pub(super) fn takes_drops(&self) -> bool {
        self.connected() && !self.node.mobile && self.greeting.as_ref().is_some_and(|greeting| greeting.can.drops)
    }

    /// Continua lá um arrasto que atravesse.
    pub(super) fn takes_carries(&self) -> bool {
        self.takes_drops() && self.greeting.as_ref().is_some_and(|greeting| greeting.can.carries)
    }
}

impl Hub {
    /// Os nós para lá de cada borda que os recebem. Só os que este computador controla: o destino
    /// só aceita o que vem de quem o controla.
    fn drop_sides(&self) -> Vec<(Side, String)> {
        // Num computador controlado, a borda por onde o nó entrou também dá para ele.
        let back = |peer: &Peer| Some((peer.entered_by.filter(|_| matches!(peer.node.mode.as_str(), "send" | "both"))?, peer.node.id.clone()));
        let mut sides: Vec<_> = self.peers.values().filter_map(back).collect();
        sides.extend(self.pilot.neighbours(&self.peers));
        sides.retain(|(_, node)| self.peers[node].takes_drops());
        sides
    }

    pub(super) fn strip_unused(&mut self) {
        self.carry.unused = Some(Instant::now());
    }

    pub(super) fn aim_drops(&mut self) {
        self.recheck_carry();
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
        // Com um arrasto a atravessar não se abre outra faixa.
        if self.carry.out.is_some() {
            return self.carried_over();
        }
        if self.carry.unused.is_some_and(|at| at.elapsed() < dropzone::QUIET) {
            return dropzone::dismiss();
        }
        let dragger = Dragger::of(false, &self.hands());
        let found = self.drop_sides().into_iter().find(|(at, node)| *at == side && dragger.allows(node));
        let Some((_, node)) = found else { return dropzone::dismiss() };
        let before = self.pilot.target();
        self.pilot.abort(&mut self.peers);
        if before.is_some() {
            self.crossed(before, None);
        }
        let peer = &self.peers[&node];
        // O interruptor tem de estar ligado cá e lá; um nó antigo não diz como o tem.
        let there = peer.greeting.as_ref().and_then(|greeting| greeting.takes_files) != Some(false);
        let (name, accepts) = (&peer.node.name, peer.node.clipboard_files && there);
        // Com o rato de outro nó o arrasto não atravessa: esse rato não sai daqui com o botão premido.
        // Só atravessa para quem está na grelha nessa borda: pela borda de entrada o rato não passa.
        let beyond = self.pilot.neighbours(&self.peers).iter().any(|(at, id)| *at == side && *id == node);
        let carries = accepts && beyond && dragger == Dragger::Person && peer.takes_carries() && dropzone::can_carry();
        let text = if carries {
            format!("Largar aqui para enviar para {name}. Para largar lá, recue um pouco e empurre até ao fim")
        } else if accepts {
            format!("Largar aqui para enviar para {name}")
        } else if !there {
            format!("Não dá para enviar: {name} tem «Copiar e colar ficheiros» desligado para este computador")
        } else {
            format!("Para enviar para {name}, ligue «Copiar e colar ficheiros» nos dois computadores")
        };
        let given = dropzone::show(Zone { side, text, accepts, carries });
        let events = self.events.clone();
        tokio::spawn(async move {
            let _ = events.send(match given.await {
                Given::Drop(paths) => Event::Thrown { node, paths },
                Given::Carry(paths) => Event::Carried { node, paths },
                Given::Unused => Event::StripUnused,
                Given::Nothing => return,
            });
        });
    }
}
