//! Provas entre o canal em uso e outro: medem-se os dois ao mesmo tempo e ao mesmo ritmo, e só se troca
//! se o outro ganhar em todas. Uma troca à toa custa mais do que a demora que poupa.
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::choice::{clearly_faster, same_way};
use super::state::State;
use crate::link::Link;

/// De quanto em quanto se põe outro canal à prova.
const EVERY: Duration = Duration::from_secs(10);
const ROUNDS: u32 = 5;
/// Menos respostas do que isto não provam nada.
const ENOUGH: usize = 10;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct Trials {
    pair: Option<Pair>,
    last: Option<Instant>,
    /// Quantas já se fizeram, para dar a vez a todos.
    turn: usize,
}

struct Pair {
    current: Arc<Link>,
    other: Arc<Link>,
    running: bool,
    wins: u32,
}

impl Trials {
    /// O canal que provou ser mais rápido do que `current`.
    pub fn winner(&self, current: &Arc<Link>) -> Option<Arc<Link>> {
        self.pair.as_ref().filter(|pair| pair.wins >= ROUNDS && Arc::ptr_eq(&pair.current, current)).map(|pair| pair.other.clone())
    }
}

impl Pair {
    fn begin(&mut self) {
        self.running = true;
        self.current.try_out();
        self.other.try_out();
    }
}

fn mean(samples: &[Duration]) -> Duration {
    samples.iter().sum::<Duration>() / samples.len().max(1) as u32
}

/// Conta a média: em vinte medidas o percentil 95 é uma só, e dois canais iguais trocavam à sorte. Com
/// medidas reais de um hotspot, cinco provas pela média enganam-se cerca de uma vez por hora.
fn beats(other: &Link, current: &Link) -> bool {
    let (a, b) = (other.outcome(), current.outcome());
    // Sem respostas, o canal em uso é que falhou.
    a.len() >= ENOUGH && (b.len() < ENOUGH || clearly_faster(mean(&a), mean(&b)))
}

impl State {
    /// Uma vez por segundo, com uma sessão em uso.
    pub fn compare(&mut self) {
        let apart = self.agreed().control != self.agreed().display;
        let current = if apart && self.watching { &self.display } else { &self.control };
        let Some(current) = current.clone().filter(|_| self.busy()) else { return self.trials.pair = None };
        let pair = self.trials.pair.take().filter(|pair| Arc::ptr_eq(&pair.current, &current) && pair.other.alive());
        let Some(mut pair) = pair else { return self.challenge(current) };
        if pair.running && !pair.current.trying() && !pair.other.trying() {
            pair.running = false;
            if !beats(&pair.other, &pair.current) {
                return;
            }
            pair.wins += 1;
        }
        if !pair.running && pair.wins < ROUNDS {
            pair.begin();
        }
        self.trials.pair = Some(pair);
    }

    fn challenge(&mut self, current: Arc<Link>) {
        if self.trials.last.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        let others: Vec<_> = self.alive().into_iter().filter(|link| self.rivals(link, &current)).collect();
        if others.is_empty() {
            return;
        }
        let other = others[self.trials.turn % others.len()].clone();
        (self.trials.turn, self.trials.last) = (self.trials.turn + 1, Some(Instant::now()));
        let mut pair = Pair { current, other, running: false, wins: 0 };
        pair.begin();
        self.trials.pair = Some(pair);
    }

    /// Com um meio por perto em uso, o Bluetooth fica calado, por partilhar a antena, e a internet é só de reserva.
    fn rivals(&self, link: &Link, current: &Link) -> bool {
        let near = |link: &Link| matches!(link.medium.kind, "network" | "usb");
        let kind = near(link) || link.medium.kind != "gateway" && !near(current);
        kind && !link.stale() && !same_way(link, current) && self.carries(link, self.agreed().either())
    }
}
