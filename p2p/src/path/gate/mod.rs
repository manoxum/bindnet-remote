//! A porta: o que não vem de um endereço do outro nó deita-se fora aqui, antes de a biblioteca QUIC
//! ver um só byte. Encontrado o outro lado, só passa o endereço por onde ele fala.
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::Notify;

use crate::path::knock::{Key, Knock, SIZE};
use crate::path::socket::Sockets;
mod quic;

use quic::plain;

/// Endereços que se aprendem além dos que vieram em ROUTES.
const MAX_LEARNED: usize = 8;

pub struct Gate {
    sockets: Sockets,
    key: Key,
    /// Os de ROUTES e, a seguir, os que se aprenderam.
    known: Mutex<Vec<SocketAddr>>,
    room: usize,
    /// Respostas às nossas perguntas, pela ordem em que chegaram: a primeira é o caminho mais rápido.
    answered: Mutex<Vec<SocketAddr>>,
    news: Notify,
    heard: AtomicBool,
    only: OnceLock<SocketAddr>,
}

impl Gate {
    pub fn new(sockets: Sockets, key: Key, known: Vec<SocketAddr>) -> Arc<Gate> {
        let room = known.len() + MAX_LEARNED;
        Arc::new(Gate {
            sockets,
            key,
            known: Mutex::new(known),
            room,
            answered: Mutex::default(),
            news: Notify::new(),
            heard: AtomicBool::new(false),
            only: OnceLock::new(),
        })
    }

    /// Pergunta em todos os endereços de uma vez.
    pub fn knock(&self) {
        let (packet, known) = (self.key.ask(), self.known.lock().unwrap().clone());
        for address in known {
            let _ = self.sockets.try_send(&packet, address);
        }
    }

    /// O próximo endereço por onde se passa nos dois sentidos.
    pub async fn found(&self, skip: usize) -> SocketAddr {
        loop {
            let news = self.news.notified();
            if let Some(address) = self.answered.lock().unwrap().get(skip) {
                return *address;
            }
            news.await;
        }
    }

    /// Daqui em diante só passa este endereço.
    pub fn close_to(&self, address: SocketAddr) {
        let _ = self.only.set(plain(address));
    }

    /// Chegou alguma coisa do outro nó.
    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    /// O pacote é para a biblioteca QUIC?
    fn admit(&self, from: SocketAddr, packet: &[u8]) -> bool {
        if self.only.get().is_some_and(|only| *only != from) {
            return false;
        }
        // Só com este tamanho se faz a conta da assinatura.
        if packet.len() == SIZE
            && let Some(knock) = self.key.read(packet)
        {
            self.knocked(from, knock);
            return false;
        }
        self.only.get().is_some() || self.known.lock().unwrap().contains(&from)
    }

    fn knocked(&self, from: SocketAddr, knock: Knock) {
        let mut known = self.known.lock().unwrap();
        if !known.contains(&from) {
            if known.len() >= self.room {
                return;
            }
            known.push(from);
        }
        drop(known);
        self.heard.store(true, Ordering::Relaxed);
        match knock {
            Knock::Ask(number) => drop(self.sockets.try_send(&self.key.answer(number), from)),
            Knock::Answer(_) => {
                let mut answered = self.answered.lock().unwrap();
                if !answered.contains(&from) {
                    answered.push(from);
                    self.news.notify_waiters();
                }
            }
        }
    }
}
