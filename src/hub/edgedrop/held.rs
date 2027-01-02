//! Um botão premido junto à borda: decide se se abre a faixa, ou se se apanha o arrasto para o
//! outro lado, e regista o que o impede.
use std::path::PathBuf;

use super::note::{fresh, note};

pub(super) mod reach;
pub(super) mod view;
use crate::appwindow::doors;
use crate::appwindow::drag::Dragger;
use crate::dropzone::{self, Given, Zone};
use crate::hub::{Event, Hub};
use crate::wire::frames::Side;

impl Hub {
    /// Largados no círculo sem o rato ter chegado ao extremo.
    pub(in crate::hub) fn edge_dropped(&mut self, side: Side, paths: Vec<PathBuf>) {
        let dragger = Dragger::of(false, &self.hands());
        let found = self.drop_sides().into_iter().find(|(at, node)| *at == side && dragger.allows(node));
        // Numa projeção manda a grelha de quem mostra, mesmo que aqui haja alguém desse lado.
        if self.dropped_in_view(side, &dragger, &paths) {
            return;
        }
        let busy = self.pilot.carries_back() || self.carry.out.is_some() || self.carry.offer.is_some();
        let Some((_, node)) = found.filter(|_| !busy) else {
            return note("largado na porta, mas esse lado não recebe este arrasto (ou há uma travessia a meio)");
        };
        let peer = &self.peers[&node];
        // Pela borda de entrada só se volta para quem arrasta, ou larga-se em quem já mandava.
        let beyond = self.pilot.neighbours(&self.peers).iter().any(|(at, id)| *at == side && *id == node);
        let entry = !beyond && dragger != Dragger::Node(node.clone()) && !matches!(peer.node.mode.as_str(), "send" | "both");
        let off = peer.greeting.as_ref().and_then(|greeting| greeting.takes_files) == Some(false) || !peer.node.clipboard_files;
        if entry || off {
            return note("largado na porta, mas o envio de ficheiros para lá não está permitido");
        }
        self.throw_files(&node, paths);
    }

    /// O rato fica cá e a faixa diz para onde vai o que se largar.
    pub(in crate::hub) fn edge_held(&mut self, side: Side) {
        // Retomado no nó: o arrasto é lá, aqui não há nada para apanhar.
        if self.pilot.carries_back() {
            return dropzone::dismiss();
        }
        // Com um arrasto a atravessar não se abre outra faixa.
        if self.carry.out.is_some() {
            self.carried_over();
            return dropzone::dismiss();
        }
        if self.carry.offer.is_some() {
            self.offer_crossed();
            return dropzone::dismiss();
        }
        // O arrasto está dentro da janela que mostra outro computador: aqui não há nenhum para apanhar.
        if self.pull_waits(side) {
            return dropzone::dismiss();
        }
        // Um arrasto de ficheiros que o sistema confirma não é o «premido» falso que isto trava.
        if self.carry.unused.is_some_and(|at| at.elapsed() < dropzone::QUIET) && !doors::dragging() {
            note("botão premido na borda logo depois de uma faixa sem arrasto: o rato passa");
            return dropzone::dismiss();
        }
        let dragger = Dragger::of(false, &self.hands());
        let found = self.drop_sides().into_iter().find(|(at, node)| *at == side && dragger.allows(node));
        // Arrastado por quem me mostra num monitor: vale qualquer das portas da grelha dele.
        let viewer = self.view_taker(side, &dragger);
        let Some((_, node)) = viewer.map(|node| (side, node)).or(found) else {
            note(match dragger {
                Dragger::Unknown => "arrasto feito à distância sem se saber por quem: não passa",
                _ => "nenhum nó dessa borda recebe este arrasto (ligação, versão, acordo ou de quem é o arrasto)",
            });
            return dropzone::dismiss();
        };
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
        // Pela borda de entrada só se volta para quem pôs o botão, ou larga-se na faixa de quem já mandava.
        let theirs = dragger == Dragger::Node(node.clone());
        if !beyond && !theirs && !matches!(peer.node.mode.as_str(), "send" | "both") {
            note("pela borda de entrada só se volta para quem está a arrastar");
            return dropzone::dismiss();
        }
        // Por referência não há faixa onde largar: apanham-se os caminhos e o rato segue.
        let take = accepts && (beyond || theirs) && peer.takes_ghost() && dropzone::can_take();
        let carries = !take && accepts && beyond && dragger == Dragger::Person && peer.takes_carries() && dropzone::can_carry();
        fresh();
        note(match () {
            _ if take => "a apanhar o arrasto para atravessar por referência",
            _ if !accepts => "faixa só com aviso: «Copiar e colar ficheiros» desligado cá ou lá",
            _ if !(beyond || theirs) => "faixa de largar: nessa borda o rato não atravessa",
            _ if !peer.takes_ghost() => "faixa de largar: o outro nó não faz a travessia por referência",
            _ => "faixa de largar: este sistema ainda não sabe mostrar a referência (extensão do GNOME antiga?)",
        });
        // A primeira linha é o título do cartão; a segunda, o apoio.
        let text = if take {
            format!("A levar para {name}\nContinue a arrastar")
        } else if carries {
            format!("Enviar para {name}\nLargue aqui, ou empurre até ao fim para largar lá")
        } else if accepts {
            format!("Enviar para {name}\nLargue aqui os ficheiros")
        } else if !there {
            format!("Não dá para enviar\n{name} tem «Copiar e colar ficheiros» desligado para este computador")
        } else {
            format!("Não dá para enviar a {name}\nLigue «Copiar e colar ficheiros» nos dois computadores")
        };
        let given = dropzone::show(Zone { side, text, accepts, carries, take });
        let events = self.events.clone();
        tokio::spawn(async move {
            let _ = events.send(match given.await {
                Given::Drop(paths) => Event::Thrown { node, paths },
                Given::Carry(paths) => Event::Carried { node, paths },
                Given::Caught(paths) => Event::Caught { node, paths },
                Given::Unused => Event::StripUnused,
                Given::Nothing => return note("a faixa fechou sem largar nem apanhar nada"),
            });
        });
    }
}
