//! A faixa de largar ficheiros vista pela extensão: perguntar pelo botão, pô-la no lugar e, enquanto
//! existe, tirar a barreira desse lado (senão o rato saía por cima dela).
use std::sync::atomic::{AtomicU8, Ordering};

use super::{state, tell_shell};
use crate::wire::frames::Side;

/// O lado da faixa aberta, um bit por lado.
static OPEN: AtomicU8 = AtomicU8::new(0);

pub fn ask(side: Side) {
    tell_shell(&format!(r#"{{"c":"held","side":"{}"}}"#, side.name()));
}

pub fn open(side: Side, pid: u32) {
    tell_shell(&format!(r#"{{"c":"strip","side":"{}","pid":{pid}}}"#, side.name()));
    set(1 << side as u8);
}

pub fn close() {
    set(0);
}

pub(super) fn holds(side: Side) -> bool {
    OPEN.load(Ordering::Relaxed) & (1 << side as u8) != 0
}

fn set(sides: u8) {
    OPEN.store(sides, Ordering::Relaxed);
    // A captura volta a pôr as barreiras, com a regra nova.
    state().dragging.send_modify(|_| {});
}
