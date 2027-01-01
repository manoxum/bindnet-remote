//! O canal em que o `bindnet-uac` oferece a visão de um UAC. Só se transporta: vai tudo cifrado, e nada se regista.
use std::sync::Mutex;
use std::time::Duration;

use bindnet_uac::VIEW_PIPE;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc::{Sender, UnboundedSender, channel};

use super::{pipe, registry::authorized};
use crate::input::Input;

/// O maior que o ajudante manda, com folga.
const LARGEST: u32 = 64 * 1024;

/// As respostas são poucas e pequenas: se se acumulam, alguém as está a mandar de mais, e fecha-se o canal.
const WAITING: usize = 64;

/// Para o ajudante; largá-lo fecha o canal.
static HELPER: Mutex<Option<Sender<Vec<u8>>>> = Mutex::new(None);

fn helper() -> std::sync::MutexGuard<'static, Option<Sender<Vec<u8>>>> {
    HELPER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn forward(message: Vec<u8>) {
    let mut helper = helper();
    if helper.as_ref().is_some_and(|helper| helper.try_send(message).is_err()) {
        *helper = None;
    }
}

pub fn close() {
    *helper() = None;
}

/// Espera por cada pedido. Sem ninguém autorizado em HKLM, só volta a ver isso de vez em quando.
pub async fn offers(inputs: UnboundedSender<Input>) {
    while !inputs.is_closed() {
        if authorized("View").is_empty() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        if let Some(pipe) = pipe::open(VIEW_PIPE) {
            carry(pipe, &inputs).await;
            close();
            let _ = inputs.send(Input::UacView(vec![]));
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
    // Cada mensagem traz à frente o seu comprimento: o canal lê-se aos bocados.
    let read = async {
        while let Ok(size) = from.read_u32().await {
            if size == 0 || size > LARGEST {
                return;
            }
            let mut message = vec![0; size as usize];
            if from.read_exact(&mut message).await.is_err() || inputs.send(Input::UacView(message)).is_err() {
                return;
            }
        }
    };
    tokio::select! { _ = write => {}, _ = read => {} }
}
