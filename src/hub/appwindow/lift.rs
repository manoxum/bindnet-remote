//! Arrasto de janela falso: em vez de largar na borda, a janela atravessa como um esqueleto que
//! segue o ponteiro, e só onde for largado é que passa. O caminho é o da referência dos ficheiros
//! (ver `edgedrop`); aqui está quem pode, de um lado e do outro, pelos acordos de sempre.
use std::time::Duration;

use tokio::time::Instant;

use crate::appwindow::drag::Dragger;
use crate::appwindow::log::note;
use crate::appwindow::system;
use crate::dropzone;
use crate::hub::Hub;
use crate::hub::edgedrop::{CANCEL, SEND, message};
use crate::wire::frames::{CARRY, Side};

/// Entre pedir a imagem da janela e o sistema a entregar.
const READY: Duration = Duration::from_secs(10);

pub(super) struct Lifted {
    node: String,
    window: isize,
    since: Instant,
}

impl Hub {
    /// Sabe mostrar o esqueleto e o visor no fim dele.
    fn takes_skeleton(&self, node: &str) -> bool {
        let peer = self.peers.get(node);
        let shows = peer.is_some_and(|peer| peer.takes_ghost() && peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_ghost));
        shows && self.may_receive(node)
    }

    pub(super) fn lift_sides(&self) -> Vec<Side> {
        self.window_sides().into_iter().filter(|(_, node)| self.takes_skeleton(node)).map(|(side, _)| side).collect()
    }

    /// A janela a ser arrastada empurrou uma borda: as regras de quem a pode levar são as de largar.
    pub(super) fn window_pushed(&mut self, window: isize, side: Side, injected: bool) {
        let dragger = self.window_share.dragger.clone().confirmed(injected);
        let free = |node: &String| dragger.allows(node) && self.takes_skeleton(node) && self.peers[node].showing.is_none();
        let alone = dragger == Dragger::Person;
        let found = self.window_sides().into_iter().find(|(at, node)| *at == side && free(node) && (alone || self.admits(node) && !self.room.crowded()));
        let Some((_, node)) = found else { return note("esqueleto: nenhum nó dessa borda o pode mostrar; a janela fica a ser arrastada aqui") };
        // Com o rato dele só se volta para ele, e só enquanto o dele manda aqui.
        let theirs = dragger != Dragger::Person;
        if theirs && !self.peers[&node].is_steering_me() {
            return note("esqueleto: arrasto feito à distância por quem já não manda; fica como está");
        }
        let Some(seen) = system::skeleton(window) else { return note("esqueleto: não se soube o tamanho da janela") };
        if !self.offer_window(node, window, seen.size, seen.title, theirs) {
            return note("esqueleto: há outro arrasto a meio");
        }
        system::lift_cancel(window);
        note("esqueleto: a janela ficou no sítio e o rato segue para o outro computador");
    }

    /// O nó largou o esqueleto: agora sim, apanha-se a janela.
    pub(in crate::hub) fn lift_wanted(&mut self, node: String, window: isize) {
        self.window_share.lifted = Some(Lifted { node, window, since: Instant::now() });
        if let Some(moved) = system::fetch(window) {
            self.window_moved(moved);
        }
    }

    /// Para quem vai a janela largada, se é a do esqueleto e o acordo ainda o cobre.
    pub(super) fn lifted_to(&mut self, window: isize) -> Option<String> {
        let lifted = self.window_share.lifted.take_if(|lifted| lifted.window == window)?;
        let free = self.peers.get(&lifted.node).is_some_and(|peer| peer.showing.is_none());
        (lifted.since.elapsed() < READY && free && self.may_receive(&lifted.node)).then_some(lifted.node)
    }

    /// Porque é que o esqueleto de `node` não se mostra aqui: é o visor que se abre no fim, e o
    /// acordo tem de o deixar ver. `local`: é o rato daqui que o leva.
    fn skeleton_refusal(&self, node: &str, local: bool) -> Option<&'static str> {
        let Some(peer) = self.peers.get(node) else { return Some("o nó já não está ligado") };
        match () {
            _ if !peer.greeting.as_ref().is_some_and(|greeting| greeting.can.window_source) => Some("não anunciou ser origem de janelas"),
            _ if !peer.node.is_mine_to_control() || !peer.node.screen => Some("o acordo não deixa controlá-lo e ver o ecrã"),
            _ if peer.window.is_some() || peer.unseated.view => Some("já há aqui um ecrã dele aberto"),
            _ if !dropzone::can_take() => Some("este sistema não sabe mostrar o esqueleto (extensão do GNOME antiga?)"),
            _ if local && self.pilot.target().as_deref() != Some(node) => Some("o rato daqui já não está nesse nó"),
            _ if local && !self.pilot.drags_home() => Some("sem empurrão para este computador com o botão premido há pouco"),
            _ if local => None,
            _ if !peer.node.drives_me() => Some("esse nó não manda neste computador"),
            _ if !self.ready => Some("o sistema ainda não deu a permissão para mexer neste computador"),
            _ if !self.admits(node) || self.room.crowded() => Some("há gente a mais a controlar este computador"),
            _ => None,
        }
    }

    pub(in crate::hub) fn window_skeleton(&mut self, node: &str, batch: u32, size: (u16, u16), title: &str, back: bool) {
        if let Some(why) = self.skeleton_refusal(node, back) {
            note(&format!("esqueleto recusado: {why}"));
            if let Some(peer) = self.peers.get_mut(node) {
                peer.links.send(CARRY, message(CANCEL, batch, ""));
            }
            return;
        }
        let name = self.peers[node].node.name.clone();
        self.show_skeleton(node, batch, size, format!("{title} · {name}"), back);
    }

    /// Largado (`kept`) ou desistido: quem tem a janela fica a saber.
    pub(in crate::hub) fn skeleton_landed(&mut self, node: &str, batch: u32, kept: bool, local: bool) {
        let allowed = self.peers.get(node).is_some_and(|peer| peer.node.is_mine_to_control() && peer.node.screen && (local || peer.node.drives_me()));
        let Some(peer) = self.peers.get_mut(node) else { return };
        let kind = if kept && allowed { SEND } else { CANCEL };
        note(if kind == SEND { "esqueleto largado: pede-se a janela" } else { "esqueleto: desistiu-se, ou o acordo deixou de o cobrir" });
        peer.links.send(CARRY, message(kind, batch, ""));
    }
}
