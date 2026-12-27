//! Os gestos que chegam: só valem os do canal onde o outro nó disse estar, e cada um uma só vez.
use std::sync::{Arc, Weak};

use super::Set;
use crate::link::Link;
use crate::link::queue::is_gesture;
use crate::wire::frames::{HELD, RESUME, read_resume};

#[derive(Default)]
pub struct Inlet {
    from: Weak<Link>,
    /// Zero: o outro nó não conta os gestos.
    epoch: u64,
    turn: u32,
    /// Número do próximo a chegar por `from`.
    next: u64,
    /// Os anteriores a este já se fizeram.
    done: u64,
}

impl Inlet {
    fn takes(&mut self, from: &Arc<Link>, kind: u8, data: &[u8]) -> bool {
        let here = self.from.as_ptr() == Arc::as_ptr(from);
        match kind {
            RESUME => {
                from.counts();
                if let Some(start) = read_resume(data).filter(|start| start.epoch != self.epoch || start.turn > self.turn) {
                    let done = if start.epoch == self.epoch { self.done } else { start.first };
                    *self = Inlet { from: Arc::downgrade(from), epoch: start.epoch, turn: start.turn, next: start.first, done };
                }
                false
            }
            // Um nó antigo só envia HELD ao mudar para um canal.
            HELD if !from.is_counted() => {
                *self = Inlet { from: Arc::downgrade(from), ..Inlet::default() };
                true
            }
            HELD => here,
            kind if is_gesture(kind) => {
                // Antes do primeiro anúncio não há por onde escolher.
                if self.from.as_ptr() != Weak::new().as_ptr() && !here {
                    return false;
                }
                let number = self.next;
                self.next += 1;
                let new = self.epoch == 0 || number >= self.done;
                if new {
                    self.done = number + 1;
                }
                new
            }
            _ => true,
        }
    }
}

impl Set {
    /// Entrega o que chegou por este canal, se ainda valer. Os canais podem ser lidos em fios
    /// diferentes: decidir e entregar é um só passo.
    pub fn deliver(&self, from: &Arc<Link>, kind: u8, data: Vec<u8>, give: impl FnOnce(Vec<u8>)) {
        let mut state = self.state.lock().unwrap();
        if state.inlet.takes(from, kind, &data) {
            give(data);
        }
    }
}
