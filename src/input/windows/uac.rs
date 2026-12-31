//! Liga-se ao `bindnet-uac` enquanto há um UAC: só transporta o desafio dele e os gestos já
//! assinados por quem controla. Desligado (sem chaves em HKLM), nada disto acontece.
use std::sync::Mutex;
use std::time::Duration;

use bindnet_uac::{CHALLENGE_SIZE, PIPE};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::ClientOptions;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};

use crate::input::Input;

static HELPER: Mutex<Option<UnboundedSender<Vec<u8>>>> = Mutex::new(None);

pub fn forward(message: Vec<u8>) {
    if let Some(helper) = HELPER.lock().unwrap().as_ref() {
        let _ = helper.send(message);
    }
}

fn enabled() -> bool {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(r"SOFTWARE\Bindnet\Uac"), wide("Controllers"));
    let mut size = 0;
    // SAFETY: sem tampão, só se pergunta o tamanho.
    let found =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) };
    found == 0 && size >= 32
}

/// Acompanha um UAC do princípio ao fim. `false`: não há ajudante, segue-se o aviso de sempre.
pub(super) async fn session(inputs: &UnboundedSender<Input>) -> bool {
    if !enabled() {
        return false;
    }
    let mut tries = 0;
    let pipe = loop {
        match ClientOptions::new().open(PIPE) {
            Ok(pipe) => break pipe,
            Err(_) if tries < 15 => tries += 1,
            Err(_) => return false,
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let (mut from, mut to) = tokio::io::split(pipe);
    let mut challenge = vec![0; CHALLENGE_SIZE];
    if from.read_exact(&mut challenge).await.is_err() {
        return false;
    }
    let (send, mut waiting) = unbounded_channel::<Vec<u8>>();
    *HELPER.lock().unwrap() = Some(send);
    let _ = inputs.send(Input::Uac(challenge));
    let write = async {
        while let Some(message) = waiting.recv().await {
            if to.write_all(&message).await.is_err() {
                return;
            }
        }
    };
    // O ajudante não diz mais nada: a leitura só acaba quando ele sai.
    let mut byte = [0];
    tokio::select! { _ = write => {}, _ = from.read(&mut byte) => {} }
    *HELPER.lock().unwrap() = None;
    let _ = inputs.send(Input::Uac(vec![]));
    true
}
