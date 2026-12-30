//! Os caminhos até ao outro lado: quanto demora cada um, e por qual se vai agora.
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::time::Instant;

use super::quiet::Quiet;

/// Endereços que se aprendem além dos que vieram em ROUTES.
const MAX_LEARNED: usize = 8;
/// Perguntas de que ainda se aceita a resposta.
const REMEMBERED: usize = 32;
/// Voltas seguidas em que outro caminho tem de ganhar, e em que este pode ficar calado.
const WINS: u8 = 3;
const MISSES: u8 = 2;
/// O que se tem de ganhar para mudar, além de um quinto do tempo.
const WORTH: Duration = Duration::from_millis(1);

struct Way {
    address: SocketAddr,
    /// Já provou, com a assinatura, que é do outro nó.
    proved: bool,
    /// A última volta a que respondeu e quanto demorou.
    last: Option<(u16, Duration)>,
}

pub struct Ways {
    all: Vec<Way>,
    room: usize,
    turn: u16,
    asked: VecDeque<(u16, Instant)>,
    going: Option<SocketAddr>,
    rival: Option<(SocketAddr, u8)>,
    pub quiet: Quiet,
}

impl Ways {
    pub fn new(known: Vec<SocketAddr>) -> Ways {
        let room = known.len() + MAX_LEARNED;
        let all = known.into_iter().map(|address| Way { address, proved: false, last: None }).collect();
        Ways { all, room, turn: 0, asked: VecDeque::new(), going: None, rival: None, quiet: Quiet::default() }
    }

    /// Começa uma volta: o número dela e a quem se pergunta. Depois do encontro, só a quem já respondeu.
    pub fn ask(&mut self) -> (u16, Vec<SocketAddr>) {
        self.turn = self.turn.wrapping_add(1);
        self.asked.push_back((self.turn, Instant::now()));
        if self.asked.len() > REMEMBERED {
            self.asked.pop_front();
        }
        let met = self.going.is_some();
        (self.turn, self.all.iter().filter(|way| !met || way.proved).map(|way| way.address).collect())
    }

    pub fn knows(&self, from: SocketAddr) -> bool {
        self.all.iter().any(|way| way.address == from)
    }

    pub fn proved(&self, from: SocketAddr) -> bool {
        self.all.iter().any(|way| way.address == from && way.proved)
    }

    /// Chegou dali um pacote assinado. Um endereço novo só se aprende antes do encontro: depois, um
    /// pacote repetido por outra pessoa não abre nada.
    pub fn prove(&mut self, from: SocketAddr) -> bool {
        if let Some(way) = self.all.iter_mut().find(|way| way.address == from) {
            way.proved = true;
            return true;
        }
        let room = self.going.is_none() && self.all.len() < self.room;
        if room {
            self.all.push(Way { address: from, proved: true, last: None });
        }
        room
    }

    pub fn answered(&mut self, from: SocketAddr, turn: u16) {
        let Some((_, at)) = self.asked.iter().find(|(number, _)| *number == turn) else { return };
        let took = at.elapsed();
        if let Some(way) = self.all.iter_mut().find(|way| way.address == from) {
            // Uma resposta repetida ou atrasada não estraga a medida desta volta.
            if way.last.is_none_or(|(last, _)| last != turn && turn.wrapping_sub(last) < u16::MAX / 2) {
                way.last = Some((turn, took));
            }
        }
    }

    /// O mais rápido dos que já responderam, fora os que se experimentaram.
    pub fn fastest(&self, tried: &[SocketAddr]) -> Option<SocketAddr> {
        let ready = self.all.iter().filter(|way| !tried.contains(&way.address));
        ready.filter_map(|way| Some((way.last?.1, way.address))).min().map(|(_, address)| address)
    }

    /// O encontro foi aqui: a ligação já provou quem lá está.
    pub fn go(&mut self, address: SocketAddr) {
        self.prove(address);
        self.going = Some(address);
    }

    pub fn going(&self) -> Option<SocketAddr> {
        self.going
    }

    /// Quanto demorou a última volta pelo caminho por onde se vai.
    pub fn round(&self) -> Option<Duration> {
        self.all.iter().find(|way| Some(way.address) == self.going)?.last.map(|(_, took)| took)
    }

    /// Há por onde escolher.
    pub fn choice(&self) -> bool {
        self.all.iter().filter(|way| way.last.is_some()).count() > 1
    }

    /// Acaba uma volta: muda-se para um caminho que ganha várias seguidas, ou que responde quando
    /// este se calou. `true` se algo está por decidir, para se perguntar outra vez mais cedo.
    pub fn review(&mut self) -> bool {
        let Some(going) = self.going else { return false };
        let of = |address| self.all.iter().find(|way| way.address == address).and_then(|way| way.last).filter(|(turn, _)| *turn == self.turn);
        let best = self.all.iter().filter_map(|way| Some((of(way.address)?.1, way.address))).filter(|(_, address)| *address != going).min();
        let better = best.and_then(|(took, address)| match of(going) {
            None => Some((address, MISSES)),
            Some((_, now)) => (took + WORTH < now && took * 5 < now * 4).then_some((address, WINS)),
        });
        let Some((address, needed)) = better else {
            self.rival = None;
            return false;
        };
        let wins = self.rival.filter(|(rival, _)| *rival == address).map_or(1, |(_, wins)| wins + 1);
        self.rival = Some((address, wins));
        if wins >= needed {
            (self.going, self.rival) = (Some(address), None);
        }
        true
    }
}

#[cfg(test)]
mod tests;
