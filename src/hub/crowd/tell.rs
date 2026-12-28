//! O que cada um fica a saber dos outros.
use tokio::time::Instant;

use super::arbiter::Refusal;
use super::{CURSORS_EVERY, Hub, WARN_EVERY};
use crate::input::Watching;
use crate::wire::crowd::{ACTING, Crowd, Cursor, MAX_PEOPLE, NOWHERE, Person, TYPING, cursors, short};
use crate::wire::frames::{CROWD, CURSORS};
use crate::wire::messages::encode;

fn share(value: f64) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round() as u16
}

impl Hub {
    /// O lugar na configuração serve de número: muda pouco e a lista vai sempre à frente.
    fn number(&self, node: &str) -> u8 {
        self.peers.keys().position(|id| id == node).map_or(0, |at| (at + 1).min(255) as u8)
    }

    fn name_of(&self, node: &str) -> String {
        self.peers.get(node).map(|peer| short(&peer.node.name)).unwrap_or_default()
    }

    pub(super) fn explain(&self, refusal: &Refusal) -> String {
        match refusal {
            Refusal::Pointer(node) => format!("O rato está com «{}».", self.name_of(node)),
            Refusal::Keyboard(node) => format!("O teclado está com «{}». Clique onde quer escrever.", self.name_of(node)),
            Refusal::Seated => "A pessoa ao computador está a usá-lo.".into(),
        }
    }

    pub(in crate::hub) fn full(&self) -> String {
        match self.room.max {
            1 => "Já está outra pessoa neste computador, que só aceita uma de cada vez.".into(),
            most => format!("Já estão {most} pessoas neste computador, o máximo que ele aceita."),
        }
    }

    fn list(&self, node: &str, refused: String) -> Crowd {
        let now = Instant::now();
        let person = |id: &String| Person {
            id: self.number(id),
            name: self.name_of(id),
            color: self.room.colors.of(id).into(),
            controls: self.peers[id].node.drives_me(),
        };
        let people = self.peers.iter().filter(|(_, peer)| self.is_inside(peer)).map(|(id, _)| person(id)).take(MAX_PEOPLE).collect();
        Crowd { people, me: self.number(node), shared: *self.room.shared.borrow() == Watching::Many, seated: self.room.arbiter.seated(now), refused }
    }

    /// Conta a quem cá está quem são os outros, se mudou.
    pub(in crate::hub) fn tell_room(&mut self) {
        let inside: Vec<String> = self.peers.iter().filter(|(_, peer)| self.is_inside(peer)).map(|(id, _)| id.clone()).collect();
        self.room.colors.keep(inside.iter());
        self.room.told.retain(|id, _| inside.contains(id));
        self.room.warned.retain(|id, _| self.peers.contains_key(id));
        for node in inside.iter().filter(|id| self.peers[*id].knows_cursors()) {
            let list = encode(&self.list(node, String::new()));
            if self.room.told.get(node) != Some(&list) {
                self.peers[node].links.send(CROWD, list.clone());
                self.room.told.insert(node.clone(), list);
            }
        }
    }

    /// Diz a um deles porque não se fez o que ele quis.
    pub(super) fn warn(&mut self, node: &str, why: String) {
        let now = Instant::now();
        let recent = self.room.warned.get(node).is_some_and(|at| now < *at + WARN_EVERY);
        if !recent && self.peers.get(node).is_some_and(|peer| peer.knows_cursors()) {
            self.room.warned.insert(node.into(), now);
            self.peers[node].links.send(CROWD, encode(&self.list(node, why)));
        }
    }

    /// Onde anda cada cursor, para quem está a ver.
    pub(super) fn draw_cursors(&mut self, now: Instant) {
        if !self.room.moved || now < self.room.cursors_at + CURSORS_EVERY {
            return;
        }
        self.room.moved = false;
        if *self.room.shared.borrow() != Watching::Many {
            return;
        }
        let arbiter = &self.room.arbiter;
        let cursor = |id: &String| {
            let at = arbiter.guests.get(id)?.at;
            let (x, y) = at.map_or((0, 0), |(x, y)| (share(x), share(y)));
            let flag = |on: bool, flag: u8| if on { flag } else { 0 };
            let flags = flag(arbiter.acting(id, now), ACTING) | flag(arbiter.typing(id), TYPING) | flag(at.is_none(), NOWHERE);
            arbiter.present(id, now).then(|| Cursor { id: self.number(id), x, y, flags })
        };
        let all = cursors(&self.peers.keys().filter_map(cursor).take(MAX_PEOPLE).collect::<Vec<_>>());
        if all == self.room.cursors {
            return;
        }
        for peer in self.peers.values().filter(|peer| peer.draws_cursors()) {
            peer.links.send(CURSORS, all.clone());
        }
        (self.room.cursors, self.room.cursors_at) = (all, now);
    }
}
