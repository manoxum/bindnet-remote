//! O que passa por um canal enquanto está aberto.
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::time::timeout;

use super::Link;
use crate::wire::conn::{Reader, Writer};
use crate::wire::frames::{PING, PONG};

impl Link {
    /// Serve o canal até cair; `receive` é chamado por ordem.
    pub async fn run(&self, mut reader: Reader, writer: Writer, mut receive: impl FnMut(u8, Vec<u8>)) {
        let read = async {
            while let Ok(Ok((kind, data))) = timeout(self.health.rhythm.dead, reader.read()).await {
                self.arrived(kind, data, &mut receive);
            }
        };
        tokio::select! {
            _ = read => {}
            _ = self.write(writer) => {}
            _ = self.ping() => {}
            _ = self.closing() => {}
        }
        self.ended();
    }

    pub fn arrived(&self, kind: u8, data: Vec<u8>, receive: &mut impl FnMut(u8, Vec<u8>)) {
        self.health.answered();
        self.meter.received(data.len());
        self.carried(kind, &data);
        match kind {
            PING => self.queue.control(PONG, data),
            PONG => self.health.measure(&data),
            _ => receive(kind, data),
        }
    }

    /// Acaba quando alguém manda fechar.
    pub async fn closing(&self) {
        self.closing.notified().await;
    }

    pub fn ended(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    /// Tempo sem notícias ao fim do qual se dá por caído.
    pub fn patience(&self) -> Duration {
        self.health.rhythm.dead
    }

    /// Saíram estes bytes.
    pub fn moved(&self, bytes: usize) {
        self.meter.sent(bytes);
    }

    async fn write(&self, mut writer: Writer) {
        loop {
            let (kind, data) = self.queue.next().await;
            self.carried(kind, &data);
            if !matches!(timeout(self.health.rhythm.dead, writer.write_with(kind, &data, |bytes| self.meter.sent(bytes))).await, Ok(Ok(()))) {
                return;
            }
        }
    }

    pub async fn ping(&self) {
        loop {
            self.ask();
            self.health.rest().await;
        }
    }

    pub(in crate::link) fn ask(&self) {
        self.queue.control(PING, self.health.ask().to_vec());
    }

    /// Chegou algo do outro lado.
    #[cfg(test)]
    pub(in crate::link) fn touch(&self) {
        self.health.answered();
    }
}
