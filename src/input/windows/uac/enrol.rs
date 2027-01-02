//! O canal do processo elevado que liga quem vê. Só se transporta, e só para um processo de administrador.
use std::time::Duration;

use bindnet_uac::ENROL_PIPE;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

use super::pipe;

/// Maior do que tudo o que ele manda.
const LARGEST: usize = 128;

/// Espera que a pessoa aprove o UAC e leva o que se disser; `hear` com nada: acabou.
pub async fn carry(patience: Duration, mut waiting: UnboundedReceiver<Vec<u8>>, hear: impl Fn(Vec<u8>)) {
    let search = async {
        loop {
            if let Some(pipe) = pipe::open_elevated(ENROL_PIPE) {
                return pipe;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    };
    if let Ok(pipe) = tokio::time::timeout(patience, search).await {
        let (mut from, mut to) = tokio::io::split(pipe);
        let write = async {
            while let Some(message) = waiting.recv().await {
                if to.write_all(&message).await.is_err() {
                    // O que ele ainda disse continua a ler-se.
                    std::future::pending::<()>().await;
                }
            }
        };
        let read = async {
            let mut message = [0; LARGEST];
            while let Ok(size @ 1..) = from.read(&mut message).await {
                hear(message[..size].to_vec());
            }
        };
        tokio::select! { _ = write => {}, _ = read => {} }
    }
    hear(vec![]);
}
