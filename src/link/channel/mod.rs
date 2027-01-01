use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use tokio::sync::Notify;
use tokio::time::Instant;

use super::health::{COMPUTERS, CONTROL, Health, Rhythm, SERVICES};
use super::meter::{Carry, Meter};
use super::queue::Queue;

mod measures;
mod peer;
mod pieces;
#[cfg(test)]
mod seen_tests;
mod send;
mod serve;

/// Por onde passa um canal. Dois canais com o mesmo `name` partilham o meio físico deste
/// lado: não servem para separar controle e ficheiros.
#[derive(Clone, Debug, PartialEq)]
pub struct Medium {
    pub kind: &'static str,
    pub name: String,
}

/// Um canal vivo até outro nó.
pub struct Link {
    pub medium: Medium,
    /// Extremos da ligação: o mesmo caminho não precisa de dois canais.
    pub path: String,
    /// Endereço do outro lado, para não voltar a ligar-lhe.
    pub remote: String,
    pub dialed: bool,
    /// Por UDP, ao lado do canal TCP do mesmo meio.
    pub udp: bool,
    pub queue: Queue,
    health: Health,
    meter: Meter,
    fits: AtomicU32,
    /// Só pode apresentar os dois (ver link/direct.rs).
    restrained: AtomicBool,
    /// O outro lado junta molduras que vão em pedaços.
    pieces: AtomicBool,
    /// O outro lado conta os gestos: os que ficaram a meio podem repetir-se noutro canal.
    resumes: AtomicBool,
    /// Abriu com a versão antiga do aperto de mão, e se os dois já podem fazer melhor.
    old: AtomicBool,
    outgrown: AtomicBool,
    since: Instant,
    /// Já disse por aqui onde vai o controle dele: não é um nó antigo.
    counted: AtomicBool,
    /// Passa pelo hotspot de um dos dois, e não por outra rede.
    hotspot: AtomicBool,
    carry: Carry,
    closed: AtomicBool,
    closing: Notify,
}

impl Link {
    pub fn new(medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Link::with(CONTROL, medium, path, remote, dialed, false)
    }

    /// Canal só para serviços: parado, quase não fala, para poupar a bateria do celular.
    pub fn for_services(medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Link::with(SERVICES, medium, path, remote, dialed, false)
    }

    pub fn for_computers(medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Link::with(COMPUTERS, medium, path, remote, dialed, false)
    }

    /// O mesmo caminho de um canal TCP, por UDP.
    pub fn over_udp(tcp: &Link) -> Arc<Link> {
        let link = Link::with(CONTROL, tcp.medium.clone(), format!("{}|udp", tcp.path), tcp.remote.clone(), tcp.dialed, true);
        link.through_hotspot(tcp.is_hotspot());
        link
    }

    fn with(rhythm: Rhythm, medium: Medium, path: String, remote: String, dialed: bool, udp: bool) -> Arc<Link> {
        Arc::new(Link {
            medium,
            path,
            remote,
            dialed,
            udp,
            queue: Queue::default(),
            health: Health::new(rhythm),
            meter: Meter::new(),
            carry: Carry::default(),
            fits: AtomicU32::new(0),
            restrained: AtomicBool::new(false),
            pieces: AtomicBool::new(false),
            resumes: AtomicBool::new(false),
            counted: AtomicBool::new(false),
            old: AtomicBool::new(false),
            outgrown: AtomicBool::new(false),
            since: Instant::now(),
            hotspot: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            closing: Notify::new(),
        })
    }

    /// Só leva serviços.
    pub fn services(&self) -> bool {
        self.health.services()
    }

    /// Espera por espaço para mais uma imagem.
    pub async fn room(&self) {
        self.queue.room().await;
    }

    /// O tipo da moldura seguinte da fila, sem a enviar.
    #[cfg(test)]
    pub async fn queued(&self) -> u8 {
        self.queue.next().await.0
    }

    #[cfg(test)]
    pub async fn queued_data(&self, wanted: u8) -> Vec<u8> {
        loop {
            let (kind, data) = self.queue.next().await;
            if kind == wanted {
                return data;
            }
        }
    }

    pub fn alive(&self) -> bool {
        !self.closed.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.closing.notify_one();
    }
}
