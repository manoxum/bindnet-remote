//! O que se quer fazer enquanto o ponteiro ou o teclado estão com outra pessoa.
use std::time::Duration;

use tokio::time::Instant;

use super::arbiter::{Arbiter, Refusal};
use crate::input::Act;

/// Uma ação espera pela vez até isto; depois já não é o que a pessoa queria.
pub(super) const WAITS: Duration = Duration::from_secs(1);
/// Entre duas teclas de quem escreve sem parar, quem já espera há isto passa à frente.
const PATIENCE: Duration = Duration::from_millis(500);
const MAX_WAITING: usize = 256;

impl Arbiter {
    pub(super) fn wait(&mut self, node: &str, act: Act, now: Instant) {
        let guest = self.guests.get_mut(node).unwrap();
        let waiting = &mut guest.waiting;
        // O sítio do gesto é o de quando ele foi feito, e não onde o cursor já vai.
        if let (true, Some((x, y)), Act::Button(..) | Act::Scroll(..)) = (waiting.is_empty(), guest.at, &act) {
            waiting.push_back((now, Act::Point(x, y)));
        }
        let count = waiting.len();
        match (waiting.back_mut(), &act) {
            (Some((_, last @ Act::Point(..))), Act::Point(..)) => *last = act,
            _ if count < MAX_WAITING => waiting.push_back((now, act)),
            // Largar cabe sempre, senão o que já espera ficava premido.
            (_, Act::Key(_, false) | Act::Button(_, false)) if count < 2 * MAX_WAITING => waiting.push_back((now, act)),
            _ => {}
        }
    }

    /// Dá a vez a quem espera há mais tempo e esquece o que já não vale a pena fazer.
    pub fn tick(&mut self, now: Instant) {
        for (node, guest) in &mut self.guests {
            while guest.waiting.front().is_some_and(|(since, _)| now >= *since + WAITS) {
                match guest.waiting.pop_front() {
                    Some((_, Act::Key(code, true) | Act::Button(code, true))) => {
                        guest.skipped.insert(code);
                        let owner = self.turn.as_ref().map(|turn| turn.node.clone());
                        self.refused.push((node.clone(), owner.map_or(Refusal::Seated, Refusal::Pointer)));
                    }
                    // Largar não passa de prazo: o que já está premido no sistema tem de sair.
                    Some((_, act @ (Act::Key(code, false) | Act::Button(code, false)))) if !guest.skipped.remove(&code) && guest.pressed.remove(&code) => {
                        self.done.push(act);
                    }
                    _ => {}
                }
            }
        }
        let first = self.guests.iter().filter_map(|(node, guest)| guest.waiting.front().map(|(since, _)| (*since, node.clone()))).min();
        if let Some((since, node)) = first
            && self.acquire(&node, now >= since + PATIENCE, now)
        {
            self.flush(&node, now);
        }
    }

    pub(super) fn flush(&mut self, node: &str, now: Instant) {
        let Some(guest) = self.guests.get_mut(node) else { return };
        for (_, act) in std::mem::take(&mut guest.waiting) {
            let guest = self.guests.get_mut(node).unwrap();
            if let Act::Key(code, false) | Act::Button(code, false) = act
                && guest.skipped.remove(&code)
            {
                continue;
            }
            if let Act::Point(x, y) = act {
                guest.at = Some((x, y));
            }
            self.pass(node, act, now);
        }
    }
}
