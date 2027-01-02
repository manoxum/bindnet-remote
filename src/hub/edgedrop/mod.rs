//! Largar ficheiros na borda: que nó os recebe de cada lado, a faixa, e o envio do que lá se larga.
//! Quem arrasta segue a regra das janelas (`Dragger`): o arrasto de um nó nunca vai para um terceiro.
//! Levado até à borda, o arrasto continua no outro ecrã: `out` é o lado de quem o leva, `into` o de
//! quem o recebe.
use tokio::time::Instant;

use super::{Hub, Peer};
use crate::dropzone;
use crate::wire::frames::Side;

mod frame;
mod held;
mod into;
mod land;
mod note;
mod offer;
mod out;
mod press;
mod previews;
mod shown;

#[cfg(test)]
pub(in crate::hub) use frame::{BACK, GHOST};
pub(in crate::hub) use frame::{CANCEL, SEND, message};
pub use out::gesture_of;

/// O arrasto que está a sair daqui e o que está a chegar.
#[derive(Default)]
pub struct Carry {
    out: Option<out::Out>,
    into: Option<into::Into>,
    dead: into::Dead,
    /// Por referência: o que daqui se oferece e o que de lá se mostra cá.
    offer: Option<offer::Offer>,
    land: land::Land,
    /// Um nó mostrado num monitor: o que sabe o mostrado e o que sabe quem o mostra.
    view: held::view::View,
    shown: land::Shown,
    /// O nó cujos ficheiros se arrastam agora para uma aplicação daqui.
    delivering: Option<String>,
    /// Quando fechou a última faixa em que nada entrou.
    unused: Option<Instant>,
    /// Onde vai o ponteiro de quem entrou aqui, para se saber quando empurra a borda de volta.
    reach: Option<(String, held::reach::Reach)>,
}

impl Peer {
    /// Ligado, computador, e disse que guarda o que se larga na borda.
    pub(super) fn takes_drops(&self) -> bool {
        self.connected() && !self.node.mobile && self.greeting.as_ref().is_some_and(|greeting| greeting.can.drops)
    }

    /// O ecrã que se vê quando se mostra este nó, em píxeis: o principal.
    pub(super) fn shown_size(&self) -> (u32, u32) {
        let Some(greeting) = &self.greeting else { return (0, 0) };
        greeting.screens.iter().find(|screen| screen.primary).map_or((greeting.width, greeting.height), |screen| (screen.width, screen.height))
    }

    /// Mostra este computador e sabe levar o que de cá se arrasta.
    pub(super) fn takes_out(&self) -> bool {
        self.takes_ghost() && self.greeting.as_ref().is_some_and(|greeting| greeting.can.takes_out)
    }

    /// Atravessa por referência.
    pub(super) fn takes_ghost(&self) -> bool {
        self.takes_drops() && self.greeting.as_ref().is_some_and(|greeting| greeting.can.ghost)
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
        let back = |peer: &Peer| {
            let may = matches!(peer.node.mode.as_str(), "send" | "both") || peer.takes_ghost() && dropzone::can_take();
            Some((peer.entered_by.filter(|_| may)?, peer.node.id.clone()))
        };
        let mut sides: Vec<_> = self.peers.values().filter_map(back).collect();
        sides.extend(self.pilot.neighbours(&self.peers));
        sides.retain(|(_, node)| self.peers[node].takes_drops());
        sides
    }

    pub(super) fn strip_unused(&mut self) {
        note::note("a faixa fechou sem o arrasto lá entrar (saiu antes, ou o sistema não lho entregou)");
        self.carry.unused = Some(Instant::now());
    }

    pub(super) fn aim_drops(&mut self) {
        self.recheck_carry();
        self.tell_shown_ways();
        self.note_viewer();
        dropzone::aim(self.drop_sides().into_iter().map(|(side, _)| side));
        self.aim_doors();
    }

    /// Há um arrasto a meio, daqui ou para aqui.
    #[cfg(test)]
    pub(super) fn carrying_anything(&self) -> bool {
        let carry = &self.carry;
        carry.offer.is_some() || carry.out.is_some() || carry.into.is_some() || carry.land.ghost.is_some() || carry.delivering.is_some()
    }

    /// Uma porta por lado com quem receba ficheiros ou janelas, só no monitor que na grelha dá para ele.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn doors(&self) -> Vec<crate::appwindow::doors::Door> {
        let found = self.pilot.beside(&self.peers);
        let mut beside: Vec<_> = self.drop_sides().into_iter().chain(self.window_sides()).chain(self.mirror_sides()).collect();
        // Controlado por outro, a grelha que conta é a dele: daqui só se volta para quem entrou.
        let steered = self.peers.values().any(Peer::is_steering_me);
        beside.retain(|(side, node)| !steered || self.peers[node].is_steering_me() && self.peers[node].entered_by == Some(*side));
        let doors = beside.into_iter().flat_map(|(side, node)| {
            let entry = self.peers[&node].entered_by == Some(side);
            let on = found.iter().filter(|beside| !entry && beside.side == side && beside.node == node).map(|beside| Some(beside.on));
            let name = self.peers[&node].node.name.clone();
            let on: Vec<_> = if entry { vec![None] } else { on.collect() };
            on.into_iter().map(move |on| crate::appwindow::doors::Door { side, name: name.clone(), on })
        });
        doors.chain(self.view_doors()).collect()
    }

    #[cfg(not(target_os = "macos"))]
    fn aim_doors(&self) {
        crate::appwindow::doors::tell(self.doors());
    }

    #[cfg(target_os = "macos")]
    fn aim_doors(&self) {}

    /// O rato saiu por uma borda: se lá há quem receba, pergunta-se se levava um botão premido.
    pub(super) fn probe_edge(&self, side: Side) {
        if self.drop_sides().iter().any(|(at, _)| *at == side) {
            dropzone::ask(side);
        }
    }
}
