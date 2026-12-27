//! A câmara e o micro dos celulares neste computador: uma ligação própria por aparelho, que só
//! existe enquanto a autorização dada no celular valer.
mod live;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{Sender, UnboundedSender, channel, unbounded_channel};
use tokio::time::Instant;

use super::Event;
use super::peer::Task;
use super::status::describe;
use crate::devices::{Card, support};
use crate::ipc::{CardNode, CardStatus, TunnelNode, expired};
use crate::link::{Link, Media, Rules, Set};
use crate::net::Connected;
use crate::wire::cards::DEVICE_SET;
use crate::wire::conn::Secret;
use crate::wire::frames::HELLO;
use crate::wire::messages::{Greeting, encode};
use live::{Live, Shown};

/// Molduras à espera do descodificador. O celular só envia o que lhe confirmam; quem ignorar
/// isso perde o que não couber.
const WAITING: usize = 64;
/// De quanto em quanto, no máximo, se volta a ver o que este computador tem instalado.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

struct Slot {
    node: String,
    card: CardNode,
    secret: Secret,
    links: Arc<Set>,
    frames: Sender<(u8, Vec<u8>)>,
    stop: UnboundedSender<()>,
    shown: Shown,
    _live: Task,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.links.close();
    }
}

#[derive(Default)]
pub struct Deck {
    slots: BTreeMap<String, Slot>,
    pub support: Option<support::Support>,
    looked: Option<Instant>,
}

impl Deck {
    /// Tira os aparelhos da lista dos celulares e fica com eles; o que saiu dela acaba já.
    pub fn keep(&mut self, tunnels: &mut [TunnelNode], events: &UnboundedSender<Event>) {
        let mut wanted = BTreeMap::new();
        for tunnel in tunnels.iter_mut() {
            for card in std::mem::take(&mut tunnel.cards) {
                if let Some(secret) = card.secret(tunnel.issuer) {
                    wanted.insert(card.id.clone(), (card, secret, tunnel.node.clone(), tunnel.name.clone()));
                }
            }
        }
        self.slots.retain(|id, slot| wanted.get(id).is_some_and(|(_, secret, ..)| secret.key == slot.secret.key));
        for (id, (card, secret, node, name)) in wanted {
            match self.slots.get_mut(&id) {
                Some(slot) => slot.update(card),
                None => drop(self.slots.insert(id, Slot::new(card, secret, node, name, events))),
            }
        }
        if !tunnels.is_empty() && self.looked.is_none_or(|at| at.elapsed() > LOOK_AGAIN) {
            self.looked = Some(Instant::now());
            let events = events.clone();
            tokio::task::spawn_blocking(move || events.send(Event::Support(support::look())));
        }
    }

    /// Fica com o canal se for de um aparelho; senão devolve-o.
    pub fn join(&self, new: Connected, hello: &Greeting) -> Option<Connected> {
        let Some(slot) = self.slots.values().find(|slot| slot.secret.id == new.node) else { return Some(new) };
        if expired(slot.card.expires_at) {
            return None;
        }
        let link = Link::new(new.medium, new.path, new.remote, new.dialed);
        if slot.links.add(link.clone()) {
            link.send(HELLO, encode(hello));
            let frames = slot.frames.clone();
            tokio::spawn(async move { link.run(new.reader, new.writer, |kind, data| drop(frames.try_send((kind, data)))).await });
        }
        None
    }

    pub fn describe(&self) -> BTreeMap<String, BTreeMap<String, CardStatus>> {
        let mut found: BTreeMap<String, BTreeMap<String, CardStatus>> = BTreeMap::new();
        for slot in self.slots.values() {
            let mut status = slot.shown.lock().unwrap().clone();
            status.links = slot.links.links().iter().map(|link| describe(link, if status.state == live::ON { "devices" } else { "idle" })).collect();
            found.entry(slot.node.clone()).or_default().insert(slot.card.device.clone(), status);
        }
        found
    }
}

impl Slot {
    fn new(card: CardNode, secret: Secret, node: String, name: String, events: &UnboundedSender<Event>) -> Slot {
        let links = Set::new(secret.issuer);
        links.accept(Rules::only(near(&card.media)));
        let ((frames, incoming), (stop, stops)) = (channel(WAITING), unbounded_channel());
        let shown = Shown::default();
        let live = Live::new(Card { device: card.device.clone(), id: node.clone(), name }, card.expires_at, links.clone(), shown.clone(), events.clone());
        Slot { node, card, secret, links, frames, stop, shown, _live: Task::spawn(live.run(incoming, stops)) }
    }

    fn update(&mut self, card: CardNode) {
        self.links.accept(Rules::only(near(&card.media)));
        if card.stop > self.card.stop {
            let _ = self.stop.send(());
        }
        if card.turn() > self.card.turn() {
            self.links.send(DEVICE_SET, card.wish.to_string().into_bytes());
        }
        self.card = card;
    }
}

/// Só rede e cabo, venha o que vier na lista: a imagem de uma pessoa não sai pela internet.
fn near(names: &[String]) -> Media {
    let mut names: Vec<String> = names.iter().filter(|name| ["network", "usb"].contains(&name.as_str())).cloned().collect();
    // Uma lista vazia valeria pela escolha comum, que aceita mais.
    names.push("none".into());
    Media::mine(&names)
}
