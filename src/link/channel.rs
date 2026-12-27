use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::timeout;

use super::health::{CONTROL, Health, Rhythm, SERVICES, SILENT_AFTER, STALE_AFTER, UNKNOWN};
use super::meter::{Meter, Rate};
use super::queue::Queue;
use crate::wire::conn::{Reader, Writer};
use crate::wire::frames::{PING, PONG};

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
    queue: Queue,
    health: Health,
    meter: Meter,
    fits: AtomicU32,
    closed: AtomicBool,
    closing: Notify,
}

impl Link {
    pub fn new(medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Link::with(CONTROL, medium, path, remote, dialed)
    }

    /// Canal só para serviços: parado, quase não fala, para poupar a bateria do celular.
    pub fn for_services(medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Link::with(SERVICES, medium, path, remote, dialed)
    }

    fn with(rhythm: Rhythm, medium: Medium, path: String, remote: String, dialed: bool) -> Arc<Link> {
        Arc::new(Link {
            medium,
            path,
            remote,
            dialed,
            queue: Queue::default(),
            health: Health::new(rhythm),
            meter: Meter::new(),
            fits: AtomicU32::new(0),
            closed: AtomicBool::new(false),
            closing: Notify::new(),
        })
    }

    /// Serve o canal até cair; `receive` é chamado por ordem.
    pub async fn run(&self, mut reader: Reader, writer: Writer, mut receive: impl FnMut(u8, Vec<u8>)) {
        let read = async {
            while let Ok(Ok((kind, data))) = timeout(self.health.rhythm.dead, reader.read()).await {
                self.health.answered();
                self.meter.received(data.len());
                match kind {
                    PING => self.queue.control(PONG, data),
                    PONG => self.health.measure(&data),
                    _ => receive(kind, data),
                }
            }
        };
        tokio::select! {
            _ = read => {}
            _ = self.write(writer) => {}
            _ = self.ping() => {}
            _ = self.closing.notified() => {}
        }
        self.closed.store(true, Ordering::Relaxed);
    }

    async fn write(&self, mut writer: Writer) {
        loop {
            let (kind, data) = self.queue.next().await;
            if !matches!(timeout(self.health.rhythm.dead, writer.write_with(kind, &data, |bytes| self.meter.sent(bytes))).await, Ok(Ok(()))) {
                return;
            }
        }
    }

    async fn ping(&self) {
        loop {
            self.ask();
            self.health.rest().await;
        }
    }

    pub(super) fn ask(&self) {
        self.queue.control(PING, self.health.ask().to_vec());
    }

    /// Chegou algo do outro lado.
    #[cfg(test)]
    pub(super) fn touch(&self) {
        self.health.answered();
    }

    /// Tempo de ida e volta suavizado.
    pub fn rtt(&self) -> Duration {
        self.measured().unwrap_or(UNKNOWN)
    }

    /// `None` até à primeira medição.
    pub fn measured(&self) -> Option<Duration> {
        self.health.rtt()
    }

    /// O que está a passar agora.
    pub fn rate(&self) -> Rate {
        self.meter.rate()
    }

    /// Tempo de ida e volta com o canal livre.
    pub fn base(&self) -> Duration {
        self.health.base()
    }

    /// Ainda aberto mas calado: o meio pode ter caído sem o sistema o dizer.
    pub fn stale(&self) -> bool {
        self.health.waiting() > STALE_AFTER
    }

    /// Há uma medida por responder há mais do que o canal costuma demorar.
    pub fn silent(&self) -> bool {
        self.health.waiting() > SILENT_AFTER
    }

    pub fn send(&self, kind: u8, data: Vec<u8>) {
        self.health.used();
        self.queue.control(kind, data);
    }

    /// `false` se o canal não está a acompanhar.
    pub fn send_media(&self, kind: u8, data: Vec<u8>, limit: usize) -> bool {
        self.health.used();
        self.queue.media(kind, data, limit)
    }

    /// Espera por espaço para mais uma imagem.
    pub async fn room(&self) {
        self.queue.room().await;
    }

    /// Bytes que já saíram por aqui.
    pub fn passed(&self) -> u64 {
        self.meter.passed()
    }

    /// O que se mediu que este canal leva, em kbit/s; 0 se nunca ficou cheio.
    pub fn fits(&self) -> u32 {
        self.fits.load(Ordering::Relaxed)
    }

    pub fn fitted(&self, kbps: u32) {
        self.fits.store(kbps, Ordering::Relaxed);
    }

    pub fn send_bulk(&self, kind: u8, data: Vec<u8>) {
        self.health.used();
        self.queue.bulk(kind, data);
    }

    /// O tipo da moldura seguinte da fila, sem a enviar.
    #[cfg(test)]
    pub async fn queued(&self) -> u8 {
        self.queue.next().await.0
    }

    pub fn alive(&self) -> bool {
        !self.closed.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.closing.notify_one();
    }
}
