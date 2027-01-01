//! O que os canais precisam de saber da internet direta (ver crate::direct).
use super::media::Rules;
use super::set::Set;
use crate::wire::frames::{HELLO, ROUTES};

/// Como está com um nó, para o painel. Nunca leva endereços.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Connecting,
    Connected,
    Failed(&'static str),
}

/// O que passa num gateway que só apresenta os dois nós; as medidas do canal não chegam aqui.
pub fn introduces(kind: u8) -> bool {
    kind == HELLO || kind == ROUTES
}

impl Set {
    /// Apresentação nova: segue por todos os canais. Só por um, a antiga ainda a caminho noutro
    /// chegava depois e ficava a valer: o outro julgava que este computador não se deixa controlar.
    pub fn introduce(&self, hello: &[u8]) {
        self.state.lock().unwrap().alive().iter().for_each(|link| link.send(HELLO, hello.to_vec()));
    }

    /// O que o outro nó disse aceitar.
    pub fn respect(&self, theirs: Rules) {
        let mut state = self.state.lock().unwrap();
        (state.theirs, state.met) = (theirs, true);
        state.restrain();
    }

    /// Ficou sem canais: o próximo apresenta-se de novo. Um que ainda sirva só para apresentar já
    /// disse o que tinha a dizer.
    pub fn forget(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        let gone = state.alive().is_empty();
        if gone {
            (state.theirs, state.met) = (Rules::UNKNOWN, false);
        }
        gone
    }

    /// Aqui aceita-se este meio, mas o outro nó já disse que não o conhece ou não o quer.
    pub fn declined(&self, kind: &str) -> bool {
        let state = self.state.lock().unwrap();
        state.met && state.mine.either().has(kind) && !state.theirs.either().has(kind)
    }

    /// Como está a internet direta com este nó.
    pub fn direct(&self) -> Option<Progress> {
        self.state.lock().unwrap().direct
    }

    pub fn tell_direct(&self, progress: Option<Progress>) {
        self.state.lock().unwrap().direct = progress;
    }
}
