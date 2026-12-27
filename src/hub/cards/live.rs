use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use tokio::sync::mpsc::{Receiver, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, timeout};

use super::super::Event;
use crate::devices::{CAMERA as CAMERA_DEVICE, Card, Running};
use crate::ipc::{CardStatus, expired};
use crate::link::Set;
use crate::wire::cards::{self, CAMERA, DEVICE_ACK, DEVICE_INFO, DEVICE_STOP, DeviceInfo, MICROPHONE, Piece};

pub const ON: &str = "on";
const OFF: &str = "off";

/// Sem canal, ou sem nada a chegar, há este tempo: o dispositivo sai. Trocar de rede cabe aqui,
/// e um programa em reunião não perde a câmara por isso.
const GONE_AFTER: Duration = Duration::from_secs(3);
/// De quanto em quanto se vê se o prazo ou a ligação acabaram.
const CHECK: Duration = Duration::from_secs(1);
/// Tempo para o celular receber o aviso antes de a ligação fechar.
const GOODBYE: Duration = Duration::from_millis(200);

pub type Shown = Arc<Mutex<CardStatus>>;

/// O uso de um aparelho, do primeiro INFO ao fim.
pub struct Live {
    card: Card,
    /// Fim da autorização, em segundos; 0 = sem prazo.
    until: u64,
    links: Arc<Set>,
    shown: Shown,
    events: UnboundedSender<Event>,
    info: Option<DeviceInfo>,
    running: Option<Running>,
    /// A última entregue; uma falha pelo meio obriga a esperar por uma imagem-chave.
    last: Option<u32>,
    broken: bool,
    heard: Instant,
}

impl Live {
    pub fn new(card: Card, until: u64, links: Arc<Set>, shown: Shown, events: UnboundedSender<Event>) -> Live {
        shown.lock().unwrap().state = OFF;
        Live { card, until, links, shown, events, info: None, running: None, last: None, broken: true, heard: Instant::now() }
    }

    pub async fn run(mut self, mut frames: Receiver<(u8, Vec<u8>)>, mut stops: UnboundedReceiver<()>) {
        loop {
            tokio::select! {
                biased;
                stop = stops.recv() => match stop {
                    Some(()) => self.finish("", true),
                    None => return,
                },
                frame = frames.recv() => match frame {
                    Some((kind, data)) => self.frame(kind, &data).await,
                    None => return,
                },
                _ = sleep(CHECK), if self.info.is_some() || self.until > 0 => {}
            }
            if expired(self.until) {
                self.finish("O prazo da autorização acabou.", true);
                sleep(GOODBYE).await;
                return self.links.close();
            }
            if self.info.is_some() && self.heard.elapsed() >= GONE_AFTER {
                self.finish("A ligação ao celular caiu.", true);
            }
        }
    }

    async fn frame(&mut self, kind: u8, data: &[u8]) {
        match (kind, self.card.device == CAMERA_DEVICE) {
            (DEVICE_INFO, camera) => {
                let Some(info) = DeviceInfo::read(data).filter(|info| !camera || info.width > 0) else { return };
                self.heard = Instant::now();
                self.info = Some(info.clone());
                self.show(|shown| (shown.info, shown.problem) = (info, String::new()));
            }
            (DEVICE_STOP, _) => self.finish("", false),
            (CAMERA, true) => self.piece(cards::read_camera(data)).await,
            (MICROPHONE, false) => self.piece(cards::read_microphone(data)).await,
            _ => {}
        }
    }

    async fn piece(&mut self, piece: Option<Piece<'_>>) {
        // Sem INFO, é resto de um uso que já acabou.
        let (Some(piece), true) = (piece, self.info.is_some()) else { return };
        self.heard = Instant::now();
        let follows = self.last.is_some_and(|last| piece.seq == last.wrapping_add(1));
        if piece.key {
            self.broken = false;
        } else if !follows {
            self.broken = true;
        }
        self.last = Some(piece.seq);
        if !self.broken {
            // Um descodificador preso não pode prender também o «Parar».
            let pushed = timeout(GONE_AFTER, self.push(&piece)).await;
            if let Err(problem) = pushed.unwrap_or_else(|_| bail!("O descodificador deixou de responder.")) {
                return self.finish(&format!("{problem:#}"), true);
            }
        }
        self.links.send(DEVICE_ACK, cards::ack(piece.seq, self.broken));
    }

    async fn push(&mut self, piece: &Piece<'_>) -> Result<()> {
        if let (None, Some(info)) = (&self.running, &self.info) {
            let running = Running::start(&self.card, info).await?;
            let method = running.method();
            self.running = Some(running);
            self.show(|shown| (shown.state, shown.method) = (ON, method));
        }
        if let Some(running) = &mut self.running { running.push(piece).await } else { Ok(()) }
    }

    /// Tira o dispositivo do sistema; `tell` pede ao celular que pare de captar.
    fn finish(&mut self, problem: &str, tell: bool) {
        if tell {
            self.links.send(DEVICE_STOP, problem.as_bytes().to_vec());
        }
        (self.info, self.running, self.last, self.broken) = (None, None, None, true);
        self.show(|shown| *shown = CardStatus { state: OFF, problem: problem.into(), ..CardStatus::default() });
    }

    fn show(&self, change: impl FnOnce(&mut CardStatus)) {
        change(&mut self.shown.lock().unwrap());
        let _ = self.events.send(Event::Cards);
    }
}
