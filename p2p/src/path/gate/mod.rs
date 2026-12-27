//! A porta: o que não vem de um endereço do outro nó deita-se fora aqui, antes de a biblioteca QUIC
//! ver um só byte. Encontrado o outro lado, só passam os endereços que ele já provou serem dele, e
//! vai-se pelo mais rápido: a biblioteca vê sempre o mesmo, por isso mudar de caminho não corta nada.
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::{Instant, sleep};

use crate::path::knock::{Key, Knock, SIZE};
use crate::path::socket::Sockets;
mod quic;
mod ways;

use quic::plain;
use ways::Ways;

/// Já com uma resposta, quanto se espera por outra de um caminho mais curto que abriu depois.
const SETTLE: Duration = Duration::from_millis(60);
/// Entre voltas, com a ligação feita: em uso, parada (a tempo de os routers não se esquecerem dos
/// outros caminhos), e quando algo está por decidir.
const BUSY: Duration = Duration::from_secs(1);
const IDLE: Duration = Duration::from_secs(10);
const DOUBT: Duration = Duration::from_millis(300);
/// Pacotes por segundo a partir dos quais a ligação está em uso.
const USED: usize = 10;

pub struct Gate {
    sockets: Sockets,
    key: Key,
    ways: Mutex<Ways>,
    news: Notify,
    heard: AtomicBool,
    /// O endereço que a biblioteca QUIC conhece, seja qual for o caminho.
    name: OnceLock<SocketAddr>,
    arrived: AtomicUsize,
}

impl Gate {
    pub fn new(sockets: Sockets, key: Key, known: Vec<SocketAddr>) -> Arc<Gate> {
        let ways = Mutex::new(Ways::new(known));
        Arc::new(Gate { sockets, key, ways, news: Notify::new(), heard: AtomicBool::new(false), name: OnceLock::new(), arrived: AtomicUsize::new(0) })
    }

    /// Pergunta em todos os endereços de uma vez.
    pub fn knock(&self) {
        let (turn, addresses) = self.ways.lock().unwrap().ask();
        let packet = self.key.ask(turn);
        for address in addresses {
            let _ = self.sockets.try_send(&packet, address);
        }
    }

    /// O endereço mais rápido por onde se passa nos dois sentidos, fora os que já se experimentaram.
    pub async fn found(&self, tried: &[SocketAddr]) -> SocketAddr {
        let mut settled = false;
        loop {
            let news = self.news.notified();
            let fastest = self.ways.lock().unwrap().fastest(tried);
            match fastest {
                Some(address) if settled => return address,
                Some(_) => {
                    sleep(SETTLE).await;
                    settled = true;
                }
                None => news.await,
            }
        }
    }

    /// Daqui em diante a biblioteca só conhece este endereço, e só passa quem já provou.
    pub fn settle(self: &Arc<Self>, address: SocketAddr) {
        let address = plain(address);
        if self.name.set(address).is_ok() {
            self.ways.lock().unwrap().go(address);
            tokio::spawn(watch(Arc::downgrade(self)));
        }
    }

    /// Chegou alguma coisa do outro nó.
    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    /// Para onde vai o que a biblioteca QUIC manda para `to`.
    fn way(&self, to: SocketAddr) -> SocketAddr {
        if self.name.get() == Some(&to) { self.ways.lock().unwrap().going().unwrap_or(to) } else { to }
    }

    /// De quem é o pacote, para a biblioteca QUIC; `None` se não é para ela.
    fn admit(&self, from: SocketAddr, packet: &[u8]) -> Option<SocketAddr> {
        // Só com este tamanho se faz a conta da assinatura.
        if packet.len() == SIZE
            && let Some(knock) = self.key.read(packet)
        {
            self.knocked(from, knock);
            return None;
        }
        let ways = self.ways.lock().unwrap();
        match self.name.get() {
            Some(name) => ways.proved(from).then(|| {
                self.arrived.fetch_add(1, Ordering::Relaxed);
                *name
            }),
            None => ways.knows(from).then_some(from),
        }
    }

    fn knocked(&self, from: SocketAddr, knock: Knock) {
        let mut ways = self.ways.lock().unwrap();
        if !ways.prove(from) {
            return;
        }
        self.heard.store(true, Ordering::Relaxed);
        match knock {
            Knock::Ask(number) => drop(self.sockets.try_send(&self.key.answer(number), from)),
            Knock::Answer(turn) => {
                ways.answered(from, turn);
                self.news.notify_waiters();
            }
        }
    }
}

/// Com a ligação feita, continua a medir os outros caminhos. Acaba quando ninguém usa a porta.
async fn watch(gate: Weak<Gate>) {
    let mut since = Instant::now();
    loop {
        let Some(open) = gate.upgrade() else { return };
        let (doubt, choice) = {
            let mut ways = open.ways.lock().unwrap();
            (ways.review(), ways.choice())
        };
        let used = open.arrived.swap(0, Ordering::Relaxed) as f64 > USED as f64 * since.elapsed().as_secs_f64();
        since = Instant::now();
        open.knock();
        drop(open);
        sleep(if doubt {
            DOUBT
        } else if used && choice {
            BUSY
        } else {
            IDLE
        })
        .await;
    }
}

#[cfg(test)]
mod tests;
