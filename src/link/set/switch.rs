//! O que passa de um canal para o outro quando o controle troca: nenhum gesto se perde nem se repete.
use std::time::Duration;

use tokio::time::Instant;

use crate::link::Link;
use crate::link::queue::Left;
use crate::wire::frames::{HELD, Resume, codes, resume};

/// Sem canal durante mais do que isto, os gestos antigos já não se fazem: um clique de há minutos
/// podia cair em cima de outra coisa.
const FRESH: Duration = Duration::from_secs(2);

pub struct Switch {
    epoch: u64,
    turn: u32,
    left: Left,
    since: Option<Instant>,
}

impl Default for Switch {
    fn default() -> Switch {
        let mut epoch = [0; 8];
        // Sem aleatoriedade também não há ligação cifrada: aqui só evita dois números iguais.
        let _ = getrandom::fill(&mut epoch);
        Switch { epoch: u64::from_be_bytes(epoch).max(1), turn: 0, left: Left::default(), since: None }
    }
}

impl Switch {
    /// O controle sai deste canal. Se ele se calou com gestos por confirmar, fecha-se: o que lá ficou
    /// podia chegar atrasado.
    pub fn leave(&mut self, old: &Link) {
        let mut left = old.queue.leave();
        if old.stale() && !left.frames.is_empty() {
            old.close();
        }
        // Quem não conta os gestos fá-los-ia outra vez: só leva os que nem chegaram a sair.
        if !old.resumes() {
            left.skip(left.sent);
            left.text = None;
        }
        (self.left, self.since) = (left, Some(Instant::now()));
    }

    /// E entra neste: diz-se onde se vai, repete-se o que faltava e o que está premido.
    pub fn enter(&mut self, new: &Link, held: impl Iterator<Item = u16>) {
        let mut left = std::mem::take(&mut self.left);
        if self.since.take().is_none_or(|at| at.elapsed() > FRESH) {
            left.skip(left.frames.len());
            left.text = None;
        }
        self.turn += 1;
        let start = resume(Resume { epoch: self.epoch, turn: self.turn, first: left.first });
        new.queue.resume(start, left);
        new.send(HELD, codes(held));
    }
}
