//! A porta: o que não vem de um endereço do outro nó deita-se fora aqui, antes de a biblioteca QUIC
//! ver um só byte. Encontrado o outro lado, só passam os endereços que ele já provou serem dele, e
//! vai-se pelo mais rápido: a biblioteca vê sempre o mesmo, por isso mudar de caminho não corta nada.
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::sleep;

use crate::path::knock::{Key, Knock, SIZE};
use crate::path::socket::Sockets;
mod quic;
mod quiet;
mod watch;
mod ways;

use quic::plain;
use watch::watch;
use ways::Ways;

/// Já com uma resposta, quanto se espera por outra de um caminho mais curto que abriu depois.
const SETTLE: Duration = Duration::from_millis(60);
/// Quanto se espera por respostas quando algo está por decidir.
const DOUBT: Duration = Duration::from_millis(300);

pub struct Gate {
    sockets: Sockets,
    key: Key,
    ways: Mutex<Ways>,
    news: Notify,
    heard: AtomicBool,
    /// O endereço que a biblioteca QUIC conhece, seja qual for o caminho.
    name: OnceLock<SocketAddr>,
    arrived: AtomicUsize,
    /// Envia-se e do outro lado não vem nada.
    silence: Arc<Notify>,
}

impl Gate {
    pub fn new(sockets: Sockets, key: Key, known: Vec<SocketAddr>) -> Arc<Gate> {
        let ways = Mutex::new(Ways::new(known));
        Arc::new(Gate {
            sockets,
            key,
            ways,
            news: Notify::new(),
            heard: AtomicBool::new(false),
            name: OnceLock::new(),
            arrived: AtomicUsize::new(0),
            silence: Arc::default(),
        })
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

    /// Vai sair um pacote para `to`: se o outro lado se calou, procura-se já outro caminho.
    fn sent(&self, to: SocketAddr) {
        if self.name.get() == Some(&to) {
            let mut ways = self.ways.lock().unwrap();
            let round = ways.round();
            if ways.quiet.sent(round) {
                self.silence.notify_one();
            }
        }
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
        let mut ways = self.ways.lock().unwrap();
        match self.name.get() {
            Some(name) => ways.proved(from).then(|| {
                ways.quiet.heard();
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

#[cfg(test)]
mod tests;
