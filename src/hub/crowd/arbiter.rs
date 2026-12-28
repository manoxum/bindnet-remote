//! O sistema só tem um ponteiro e um teclado. Com um só a controlar, tudo passa como chega; com
//! mais, mover só mexe o cursor desenhado e cada ação leva o ponteiro até quem a fez.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use tokio::time::Instant;

use super::turn::Turn;
use crate::input::Act;

/// Sem gestos durante este tempo, deixou de contar como mais um a controlar.
const PRESENT: Duration = Duration::from_secs(30);
/// Depois de a pessoa sentada mexer em alguma coisa, o computador é dela.
const SEATED: Duration = Duration::from_millis(800);
/// Quem escreveu há menos do que isto só perde o teclado para quem clicar.
const OWNS_KEYBOARD: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// O rato estava com este nó.
    Pointer(String),
    Keyboard(String),
    Seated,
}

pub(super) struct Guest {
    /// Desenha o seu próprio cursor; os outros precisam de ver o ponteiro verdadeiro mexer.
    pub(super) draws: bool,
    seen: Instant,
    pub at: Option<(f64, f64)>,
    /// Premido no sistema por ele.
    pub(super) pressed: BTreeSet<u16>,
    /// Premido por ele mas não no sistema: largar também não se faz.
    pub(super) skipped: BTreeSet<u16>,
    pub(super) waiting: VecDeque<(Instant, Act)>,
}

#[derive(Default)]
pub struct Arbiter {
    pub(super) guests: BTreeMap<String, Guest>,
    pub(super) turn: Option<Turn>,
    /// Para quem está virada a janela da frente; vazio é a pessoa sentada.
    pub(super) keyboard: Option<(String, Instant)>,
    /// De quem é o sítio onde está o ponteiro.
    pub(super) placed: Option<(String, (f64, f64))>,
    seated: Option<Instant>,
    /// O que se faz já no sistema, por ordem.
    pub done: Vec<Act>,
    pub refused: Vec<(String, Refusal)>,
}

impl Arbiter {
    pub fn present(&self, node: &str, now: Instant) -> bool {
        self.guests.get(node).is_some_and(|guest| !guest.pressed.is_empty() || now < guest.seen + PRESENT)
    }

    pub fn crowded(&self, now: Instant) -> bool {
        self.guests.keys().filter(|node| self.present(node, now)).count() > 1
    }

    pub fn seated(&self, now: Instant) -> bool {
        self.seated.is_some_and(|at| now < at + SEATED)
    }

    /// O ponteiro deste nó foi posto por fora (numa janela solta): o sítio que se lhe conhecia
    /// já não vale, para um clique não o levar de volta para lá.
    pub fn unplace(&mut self, node: &str) {
        if let Some(guest) = self.guests.get_mut(node) {
            guest.at = None;
        }
    }

    /// Há ações à espera: convém voltar aqui daqui a pouco.
    pub fn waiting(&self) -> bool {
        self.guests.values().any(|guest| !guest.waiting.is_empty())
    }

    pub fn acting(&self, node: &str, now: Instant) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.node == node && (now < turn.until || !self.guests[node].pressed.is_empty()))
    }

    pub fn typing(&self, node: &str) -> bool {
        self.keyboard.as_ref().is_some_and(|(owner, _)| owner == node)
    }

    pub fn act(&mut self, node: &str, draws: bool, act: Act, now: Instant) {
        let fresh = || Guest { draws, seen: now, at: None, pressed: BTreeSet::new(), skipped: BTreeSet::new(), waiting: VecDeque::new() };
        let guest = self.guests.entry(node.into()).or_insert_with(fresh);
        (guest.draws, guest.seen) = (draws, now);
        if let Act::Point(x, y) = act {
            guest.at = Some((x, y));
        }
        if !self.crowded(now) {
            self.flush(node, now);
            return self.pass(node, act, now);
        }
        let guest = self.guests.get_mut(node).unwrap();
        if let Act::Key(code, false) | Act::Button(code, false) = act {
            return match guest.waiting.is_empty() {
                false => self.wait(node, act, now),
                true if guest.pressed.contains(&code) => self.pass(node, act, now),
                true => drop(guest.skipped.remove(&code)),
            };
        }
        let dragging = !guest.pressed.is_empty() && self.turn.as_ref().is_some_and(|turn| turn.node == node);
        let (draws, first) = (guest.draws, guest.waiting.is_empty());
        match act {
            Act::Point(..) if !first => self.wait(node, act, now),
            Act::Point(..) if draws && !dragging => {}
            // Um movimento que não se pode fazer agora já não interessa depois.
            Act::Point(..) | Act::Motion(..) | Act::Enter(..) | Act::EnterScreen(..) => {
                if first && self.acquire(node, false, now) {
                    self.pass(node, act, now);
                }
            }
            Act::Key(..) | Act::Text(_) if !self.may_type(node, now) => {
                if let Act::Key(code, true) = act {
                    self.guests.get_mut(node).unwrap().skipped.insert(code);
                }
                let owner = self.keyboard.as_ref().map(|(owner, _)| owner.clone()).unwrap_or_default();
                self.refused.push((node.into(), if owner.is_empty() { Refusal::Seated } else { Refusal::Keyboard(owner) }));
            }
            act if first && self.acquire(node, false, now) => self.pass(node, act, now),
            act => self.wait(node, act, now),
        }
    }

    fn may_type(&self, node: &str, now: Instant) -> bool {
        self.keyboard.as_ref().is_none_or(|(owner, at)| owner == node || now >= *at + OWNS_KEYBOARD || !owner.is_empty() && !self.present(owner, now))
    }

    /// A pessoa sentada mexeu no rato ou no teclado: o que os outros tinham premido larga-se.
    pub fn person(&mut self, now: Instant) {
        if let Some(turn) = self.turn.take() {
            self.drop_held(&turn.node);
        }
        (self.seated, self.keyboard, self.placed) = (Some(now), Some((String::new(), now)), None);
    }

    /// Saiu, perdeu a ligação ou deixou de poder controlar: nada dele fica premido.
    pub fn leave(&mut self, node: &str) {
        let turn = self.turn.take();
        self.drop_held(node);
        self.turn = turn.filter(|turn| turn.node != node);
        self.keyboard.take_if(|(owner, _)| owner == node);
        self.guests.remove(node);
    }
}
