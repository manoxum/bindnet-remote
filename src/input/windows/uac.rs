//! Liga-se ao `bindnet-uac` enquanto há um UAC ou uma janela de administrador: só transporta o desafio
//! dele e os gestos já assinados por quem controla. Desligado (sem chaves em HKLM), nada disto acontece.
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use bindnet_uac::{CHALLENGE_SIZE, Mode, PIPE, PublicKey, WINDOW_PIPE, signed_by};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};

use crate::input::Input;

struct Open {
    challenge: Vec<u8>,
    /// Quem pode, segundo HKLM; quem decide é o ajudante.
    authorized: Vec<PublicKey>,
    /// Largá-lo fecha o canal, e o ajudante solta o que estiver premido.
    helper: UnboundedSender<Vec<u8>>,
}

/// O UAC e a janela de administrador; o primeiro manda enquanto durar.
static OPEN: Mutex<[Option<Open>; 2]> = Mutex::new([None, None]);

fn open() -> MutexGuard<'static, [Option<Open>; 2]> {
    OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Só segue o que foi assinado para uma sessão ainda aberta: o atrasado não conta contra a seguinte.
pub fn forward(message: Vec<u8>) {
    if let Some(one) = open().iter().flatten().find(|one| message.get(1..17) == one.challenge.get(1..17)) {
        let _ = one.helper.send(message);
    }
}

/// Se quem assinou pode mexer nas janelas de administrador. O que já não é desta sessão não diz nada.
pub fn allows(message: &[u8]) -> Option<bool> {
    let open = open();
    let one = open[1].as_ref().filter(|one| message.get(1..17) == one.challenge.get(1..17))?;
    Some(signed_by(Mode::Window, &one.authorized, message))
}

/// Quem mexia numa janela de administrador saiu.
pub fn close() {
    open()[1] = None;
}

fn authorized(value: &str) -> Vec<PublicKey> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(r"SOFTWARE\Bindnet\Uac"), wide(value));
    let mut data = [0u8; 32 * bindnet_uac::MAX_CONTROLLERS];
    let mut size = data.len() as u32;
    // SAFETY: `size` é o tamanho do tampão.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
    if read != 0 { vec![] } else { data[..size as usize].chunks_exact(32).filter_map(|key| key.try_into().ok()).collect() }
}

/// Acompanha um UAC do princípio ao fim. `false`: não há ajudante, segue-se o aviso de sempre.
pub(super) async fn session(inputs: &UnboundedSender<Input>) -> bool {
    let authorized = authorized("Controllers");
    if authorized.is_empty() {
        return false;
    }
    for _ in 0..16 {
        if let Ok(pipe) = ClientOptions::new().open(PIPE) {
            return carry(pipe, Mode::Prompt, authorized, inputs).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

/// O canal das janelas de administrador só existe enquanto há uma em foco ou debaixo do cursor.
pub(super) async fn windows(inputs: UnboundedSender<Input>) {
    while !inputs.is_closed() {
        let authorized = authorized("Windows");
        if authorized.is_empty() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        if let Ok(pipe) = ClientOptions::new().open(WINDOW_PIPE) {
            carry(pipe, Mode::Window, authorized, &inputs).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn carry(pipe: NamedPipeClient, mode: Mode, authorized: Vec<PublicKey>, inputs: &UnboundedSender<Input>) -> bool {
    let (mut from, mut to) = tokio::io::split(pipe);
    let mut challenge = vec![0; CHALLENGE_SIZE];
    if from.read_exact(&mut challenge).await.is_err() || Mode::of(&challenge) != Some(mode) {
        return false;
    }
    let (helper, mut waiting) = unbounded_channel::<Vec<u8>>();
    let place = usize::from(mode == Mode::Window);
    open()[place] = Some(Open { challenge, authorized, helper });
    tell(inputs);
    let write = async {
        while let Some(message) = waiting.recv().await {
            if to.write_all(&message).await.is_err() {
                return;
            }
        }
    };
    // Depois do primeiro só chegam desafios novos, quando se perdeu um gesto; e o fim.
    let read = async {
        let mut challenge = vec![0; CHALLENGE_SIZE];
        while from.read_exact(&mut challenge).await.is_ok() && Mode::of(&challenge) == Some(mode) {
            match open()[place].as_mut() {
                Some(one) => one.challenge.clone_from(&challenge),
                None => return,
            }
            tell(inputs);
        }
    };
    tokio::select! { _ = write => {}, _ = read => {} }
    open()[place] = None;
    tell(inputs);
    true
}

fn tell(inputs: &UnboundedSender<Input>) {
    let challenge = open().iter().flatten().next().map(|one| one.challenge.clone()).unwrap_or_default();
    let _ = inputs.send(Input::Uac(challenge));
}
