//! Uma tentativa e, se correr bem, o canal que ela abriu.
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use socket2::Socket;
use tokio::io::{AsyncReadExt, AsyncWriteExt, split};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::AbortHandle;

use super::pipe::Pipe;
use crate::home::{self, User};
use crate::meeting::{Direct, Meeting};
use crate::path::routes::Routes;

/// O que se guarda para enviar: pouco, para as teclas não esperarem atrás de imagens.
const OUT: usize = 16 << 10;
const IN: usize = 256 << 10;
const PIECE: usize = 16 << 10;
const ROUTES_PATIENCE: Duration = Duration::from_secs(3);
const CONNECT_PATIENCE: Duration = Duration::from_secs(10);

pub type Protect = Box<dyn Fn(&Socket) -> bool + Send + Sync>;

enum Order {
    Routes(SyncSender<Option<Vec<u8>>>),
    Connect(Routes, bool, SyncSender<bool>),
}

pub struct Node {
    orders: UnboundedSender<Order>,
    pipes: Arc<Pipes>,
    work: Mutex<Option<AbortHandle>>,
}

struct Pipes {
    arriving: Pipe,
    leaving: Pipe,
}

impl User for Pipes {
    fn stranded(&self) {
        self.arriving.end();
        self.leaving.end();
    }
}

impl Node {
    /// `None` se a biblioteca já falhou vezes a mais.
    pub fn open(stun: String, protect: Protect) -> Option<Node> {
        let (orders, waiting) = unbounded_channel();
        let pipes = Arc::new(Pipes { arriving: Pipe::new(IN), leaving: Pipe::new(OUT) });
        let user: Arc<dyn User> = pipes.clone();
        home::watch(Arc::downgrade(&user));
        let work = home::spawn(live(stun, protect, waiting, pipes.clone()))?;
        Some(Node { orders, pipes, work: Mutex::new(Some(work)) })
    }

    pub fn routes(&self) -> Option<Vec<u8>> {
        let (reply, answer) = sync_channel(1);
        self.orders.send(Order::Routes(reply)).ok()?;
        answer.recv_timeout(ROUTES_PATIENCE).ok()?
    }

    pub fn connect(&self, peer: &[u8], dial: bool) -> bool {
        let Ok(theirs) = Routes::read(peer) else { return false };
        let (reply, answer) = sync_channel(1);
        self.orders.send(Order::Connect(theirs, dial, reply)).is_ok() && answer.recv_timeout(CONNECT_PATIENCE).unwrap_or(false)
    }

    /// Vazio = acabou.
    pub fn read(&self, most: usize) -> Vec<u8> {
        self.pipes.arriving.read(most)
    }

    pub fn write(&self, data: &[u8]) -> bool {
        data.chunks(PIECE).all(|piece| self.pipes.leaving.write(piece))
    }

    /// Acorda quem estiver à espera, em qualquer das outras.
    pub fn close(&self) {
        self.pipes.stranded();
        if let Some(work) = self.work.lock().unwrap().take() {
            work.abort();
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.close();
    }
}

async fn live(stun: String, protect: Protect, mut orders: UnboundedReceiver<Order>, pipes: Arc<Pipes>) {
    let mut meeting = None;
    while let Some(order) = orders.recv().await {
        match order {
            Order::Routes(reply) => {
                if meeting.is_none() {
                    meeting = Meeting::prepare(&stun, &local(), false, &*protect).await.ok();
                }
                let _ = reply.send(meeting.as_ref().map(|meeting| meeting.routes(0).encode()));
            }
            Order::Connect(theirs, dial, reply) => {
                let Some(meeting) = meeting.take() else {
                    let _ = reply.send(false);
                    continue;
                };
                let direct = meeting.join(&theirs, dial).await;
                let _ = reply.send(direct.is_ok());
                if let Ok(direct) = direct {
                    carry(direct, &pipes).await;
                    return pipes.stranded();
                }
            }
        }
    }
}

async fn carry(direct: Direct, pipes: &Pipes) {
    let Direct { stream, bond: _bond, .. } = direct;
    let (mut from, mut to) = split(stream);
    let receive = async {
        let mut buffer = vec![0; PIECE];
        while let Ok(size @ 1..) = from.read(&mut buffer).await {
            if !pipes.arriving.push(&buffer[..size]).await {
                return;
            }
        }
    };
    let send = async {
        loop {
            let data = pipes.leaving.pull(PIECE).await;
            if data.is_empty() || to.write_all(&data).await.is_err() {
                return;
            }
        }
    };
    tokio::select! { _ = receive => {}, _ = send => {} }
}

/// Os endereços deste aparelho, sem os da VPN do próprio app.
fn local() -> Vec<std::net::IpAddr> {
    let found = if_addrs::get_if_addrs().unwrap_or_default();
    found.into_iter().filter(|interface| !interface.name.starts_with("tun")).map(|interface| interface.ip()).collect()
}
