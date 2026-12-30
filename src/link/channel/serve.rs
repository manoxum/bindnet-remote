//! O que passa por um canal enquanto está aberto.
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::time::timeout;

use super::Link;
use super::pieces::Pile;
use crate::wire::conn::{Reader, Writer};
use crate::wire::frames::{PIECE, PING, PONG};

impl Link {
    /// Serve o canal até cair; `receive` é chamado por ordem.
    pub async fn run(&self, mut reader: Reader, writer: Writer, mut receive: impl FnMut(u8, Vec<u8>)) {
        let read = async {
            let mut pile = Pile::default();
            loop {
                let (kind, data) = match timeout(self.health.dead(), reader.read()).await {
                    Ok(Ok(frame)) => frame,
                    Ok(Err(problem)) => break format!("erro de leitura: {problem:#}"),
                    Err(_) => break "sem notícias no prazo".into(),
                };
                if kind != PIECE {
                    self.arrived(kind, data, &mut receive);
                    continue;
                }
                self.health.answered();
                match pile.add(data) {
                    Ok(Some((kind, data))) => self.arrived(kind, data, &mut receive),
                    Ok(None) => {}
                    Err(problem) => break problem.to_string(),
                }
            }
        };
        let why = tokio::select! {
            why = read => why,
            _ = self.write(writer) => "falhou a escrita".into(),
            _ = self.ping() => "falhou o ping".into(),
            _ = self.closing() => "fechado por este lado".into(),
        };
        let (by, silent, open) = (if self.udp { " por UDP" } else { "" }, self.health.waiting().as_millis(), self.since.elapsed().as_secs());
        eprintln!("canal {}{by} fechado: {why}; sem resposta há {silent} ms; aberto há {open} s", self.medium.kind);
        self.ended();
    }

    pub fn arrived(&self, kind: u8, data: Vec<u8>, receive: &mut impl FnMut(u8, Vec<u8>)) {
        self.health.answered();
        self.meter.received(data.len());
        self.carried(kind, &data);
        match kind {
            PING => self.queue.control(PONG, data),
            PONG => {
                self.queue.confirm(&data);
                self.health.measure(&data, self.label());
            }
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
        self.health.dead()
    }

    /// Saíram estes bytes.
    pub fn moved(&self, bytes: usize) {
        self.meter.sent(bytes);
    }

    async fn write(&self, mut writer: Writer) {
        loop {
            let (kind, data) = self.queue.next().await;
            self.carried(kind, &data);
            let sent = if self.cuts(kind, data.len()) { self.put_in_pieces(&mut writer, kind, &data).await } else { self.put(&mut writer, kind, &data).await };
            if !sent {
                return;
            }
        }
    }

    /// `false` se o canal caiu.
    pub(super) async fn put(&self, writer: &mut Writer, kind: u8, data: &[u8]) -> bool {
        matches!(timeout(self.health.dead(), writer.write_with(kind, data, |bytes| self.meter.sent(bytes))).await, Ok(Ok(())))
    }

    /// Mede o canal até ele se dar por caído.
    pub async fn ping(&self) {
        while !self.health.lost() {
            self.ask();
            self.health.rest().await;
        }
    }

    pub fn ask(&self) {
        self.queue.control(PING, self.health.ask().to_vec());
    }

    /// Chegou algo do outro lado.
    #[cfg(test)]
    pub fn touch(&self) {
        self.health.answered();
    }
}
