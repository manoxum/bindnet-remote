//! O canal por onde o `bindnet-uac` recebe o PIN de quem projeta. Só existe com a sessão bloqueada. Só se transporta: o PIN
//! vai cifrado, e nada se regista.
use std::sync::Mutex;
use std::time::Duration;

use bindnet_uac::lock::{Heard, OFFER_SIZE, REPLY_SIZE};
use bindnet_uac::{PublicKey, UNLOCK_PIPE};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc::{Sender, UnboundedSender, channel};

use super::{pipe, registry::authorized};
use crate::input::Input;

/// Uma de cada vez por computador: mais do que isto é alguém a mandar de mais.
const WAITING: usize = 8;

static HELPER: Mutex<Option<Sender<Vec<u8>>>> = Mutex::new(None);

fn helper() -> std::sync::MutexGuard<'static, Option<Sender<Vec<u8>>>> {
    HELPER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `false`: não há quem receba, e não haverá resposta.
pub fn forward(message: Vec<u8>) -> bool {
    helper().as_ref().is_some_and(|helper| helper.try_send(message).is_ok())
}

/// Se esta chave está autorizada a desbloquear. Quem decide é o ajudante.
pub fn knows(key: &PublicKey) -> bool {
    authorized("Unlock").contains(key)
}

pub async fn answers(inputs: UnboundedSender<Input>) {
    while !inputs.is_closed() {
        if authorized("Unlock").is_empty() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        if let Some(pipe) = pipe::open(UNLOCK_PIPE) {
            let _ = inputs.send(Input::Unlock(Heard::Open));
            carry(pipe, &inputs).await;
            *helper() = None;
            let _ = inputs.send(Input::Unlock(Heard::Closed));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn carry(pipe: NamedPipeClient, inputs: &UnboundedSender<Input>) {
    let (mut from, mut to) = tokio::io::split(pipe);
    let (send, mut waiting) = channel::<Vec<u8>>(WAITING);
    *helper() = Some(send);
    let write = async {
        while let Some(message) = waiting.recv().await {
            if to.write_all(&message).await.is_err() {
                return;
            }
        }
    };
    // Cada resposta traz à frente o seu comprimento; vazia também conta, para a ordem bater certo.
    let read = async {
        while let Ok(size) = from.read_u32().await {
            let size = size as usize;
            if ![0, OFFER_SIZE, REPLY_SIZE].contains(&size) {
                return;
            }
            let mut message = vec![0; size];
            if from.read_exact(&mut message).await.is_err() || inputs.send(Input::Unlock(Heard::Answer(message))).is_err() {
                return;
            }
        }
    };
    tokio::select! { _ = write => {}, _ = read => {} }
}
