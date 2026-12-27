use std::time::Duration;

use tokio::time::Instant;

use super::arbiter::Arbiter;
use crate::input::Act;

/// Entre dois cliques seguidos o ponteiro não foge para outro sítio.
const AFTER_CLICK: Duration = Duration::from_millis(400);
const AFTER_KEY: Duration = Duration::from_millis(300);
/// Alguma coisa premida sem mais gestos: ficou esquecida. Só conta se outro quiser a vez.
const FORGOTTEN: Duration = Duration::from_secs(10);
const LONGEST: Duration = Duration::from_secs(60);

/// De quem são agora o ponteiro e o teclado verdadeiros.
pub(super) struct Turn {
    pub node: String,
    /// Desde quando tem alguma coisa premida sem parar.
    since: Instant,
    used: Instant,
    /// Com nada premido, fica livre a partir daqui.
    pub until: Instant,
}

impl Turn {
    pub fn take(turn: &mut Option<Turn>, node: &str, (idle, draws): (bool, bool), act: &Act, now: Instant) {
        let until = match act {
            // Volta sempre ao seu sítio antes de clicar: só mover não prende o ponteiro.
            Act::Point(..) if draws => now,
            Act::Key(..) | Act::Text(_) => now + AFTER_KEY,
            _ => now + AFTER_CLICK,
        };
        match turn.as_mut().filter(|turn| turn.node == node) {
            Some(turn) => {
                (turn.used, turn.until) = (now, until.max(turn.until));
                if idle {
                    turn.since = now;
                }
            }
            None => *turn = Some(Turn { node: node.into(), since: now, used: now, until }),
        }
    }

    pub fn forgotten(&self, now: Instant) -> bool {
        now >= self.used + FORGOTTEN || now >= self.since + LONGEST
    }
}

impl Arbiter {
    /// Faz no sistema, com o ponteiro onde este nó o tem.
    pub(super) fn pass(&mut self, node: &str, act: Act, now: Instant) {
        let guest = self.guests.get_mut(node).unwrap();
        match act {
            Act::Button(..) | Act::Scroll(..) => {
                if let Some(at) = guest.at
                    && self.placed.as_ref() != Some(&(node.into(), at))
                {
                    self.done.push(Act::Point(at.0, at.1));
                    self.placed = Some((node.into(), at));
                }
            }
            Act::Point(x, y) => self.placed = Some((node.into(), (x, y))),
            Act::Motion(..) | Act::Enter(..) | Act::EnterScreen(..) => (self.placed, guest.at) = (None, None),
            Act::Key(..) | Act::Text(_) => {}
        }
        let (idle, draws) = (guest.pressed.is_empty(), guest.draws);
        if let Act::Key(code, down) | Act::Button(code, down) = act {
            if down {
                guest.pressed.insert(code)
            } else {
                guest.pressed.remove(&code)
            };
            // O que ficou por largar de antes já não conta: engolia o largar deste.
            guest.skipped.remove(&code);
        }
        if matches!(act, Act::Button(_, true) | Act::Key(..) | Act::Text(_)) {
            self.keyboard = Some((node.into(), now));
        }
        Turn::take(&mut self.turn, node, (idle, draws), &act, now);
        self.done.push(act);
    }

    /// A vez é deste nó, se estiver livre ou se quem a tem a deixou esquecida.
    pub(super) fn acquire(&mut self, node: &str, patient: bool, now: Instant) -> bool {
        if self.seated(now) {
            return false;
        }
        let Some(turn) = self.turn.as_ref().filter(|turn| turn.node != node) else { return true };
        let idle = self.guests.get(&turn.node).is_none_or(|guest| guest.pressed.is_empty());
        if idle && (patient || now >= turn.until) {
            return true;
        }
        let forgotten = turn.forgotten(now).then(|| turn.node.clone());
        if let Some(owner) = &forgotten {
            self.drop_held(owner);
        }
        forgotten.is_some()
    }

    pub(super) fn drop_held(&mut self, node: &str) {
        let Some(guest) = self.guests.get_mut(node) else { return };
        let held = std::mem::take(&mut guest.pressed);
        self.done.extend(held.iter().map(|&code| if (0x100..0x160).contains(&code) { Act::Button(code, false) } else { Act::Key(code, false) }));
        guest.skipped.extend(held);
        self.turn = None;
    }
}
