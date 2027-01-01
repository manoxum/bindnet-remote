//! O canal em que o `bindnet-uac` oferece a visão de um UAC. Só se transporta: vai tudo cifrado, e nada se regista.
use std::sync::Mutex;
use std::time::Duration;

use bindnet_uac::VIEW_PIPE;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{pipe, registry::authorized};
use crate::input::Input;

/// O maior que o ajudante manda, com folga.
const LARGEST: usize = 64 * 1024;

/// Para o ajudante; largá-lo fecha o canal.
static HELPER: Mutex<Option<UnboundedSender<Vec<u8>>>> = Mutex::new(None);

fn helper() -> std::sync::MutexGuard<'static, Option<UnboundedSender<Vec<u8>>>> {
    HELPER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn forward(message: Vec<u8>) {
    if let Some(helper) = helper().as_ref() {
        let _ = helper.send(message);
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
    let (send, mut waiting) = unbounded_channel::<Vec<u8>>();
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
            let mut message = vec![0; size as usize];
            if message.is_empty() || message.len() > LARGEST || from.read_exact(&mut message).await.is_err() || inputs.send(Input::UacView(message)).is_err() {
                return;
            }
        }
    };
    tokio::select! { _ = write => {}, _ = read => {} }
}
