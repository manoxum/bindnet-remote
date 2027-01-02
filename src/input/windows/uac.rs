//! Liga-se ao `bindnet-uac` enquanto há um UAC, o ecrã bloqueado ou uma janela de administrador: só
//! transporta o desafio dele e os gestos já assinados por quem controla. Desligado (sem chaves em
//! HKLM), nada disto acontece. Nunca se regista o que passa (no bloqueio é o PIN ou a senha).
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use bindnet_uac::{CHALLENGE_SIZE, LOCK_PIPE, Mode, PIPE, PublicKey, WINDOW_PIPE, signed_by};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::input::Input;

pub mod enrol;
mod pipe;
mod registry;
pub mod retire;
pub mod unlock;
pub mod view;

use registry::authorized;
pub use registry::granted;

struct Open {
    challenge: Vec<u8>,
    /// Quem pode, segundo HKLM; quem decide é o ajudante.
    authorized: Vec<PublicKey>,
    /// Largá-lo fecha o canal, e o ajudante solta o que estiver premido.
    helper: UnboundedSender<Vec<u8>>,
}

/// O UAC, o bloqueio e a janela de administrador; o primeiro manda enquanto durar (o das janelas pode demorar a sair).
static OPEN: Mutex<[Option<Open>; 3]> = Mutex::new([None, None, None]);

fn open() -> MutexGuard<'static, [Option<Open>; 3]> {
    OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn place(mode: Mode) -> usize {
    match mode {
        Mode::Prompt => 0,
        Mode::Lock => 1,
        Mode::Window => 2,
    }
}

/// Só segue o que foi assinado para uma sessão ainda aberta: o atrasado não conta contra a seguinte.
pub fn forward(message: Vec<u8>) {
    if let Some(one) = open().iter().flatten().find(|one| message.get(1..17) == one.challenge.get(1..17)) {
        let _ = one.helper.send(message);
    }
}

/// Se quem assinou pode usar esta sessão. O que já não é dela não diz nada.
pub fn allows(mode: Mode, message: &[u8]) -> Option<bool> {
    let open = open();
    let one = open[place(mode)].as_ref().filter(|one| message.get(1..17) == one.challenge.get(1..17))?;
    Some(signed_by(mode, &one.authorized, message))
}

/// Se esta chave está autorizada para a sessão aberta deste modo: a quem não está não se pede que assine.
pub fn knows(mode: Mode, key: &PublicKey) -> bool {
    open()[place(mode)].as_ref().is_some_and(|one| one.authorized.contains(key))
}

/// Se esta chave está autorizada a ver os UAC dentro da projeção.
pub fn knows_view(key: &PublicKey) -> bool {
    authorized("View").contains(key)
}

/// Quem mexia saiu.
pub fn close() {
    let mut open = open();
    open[place(Mode::Lock)] = None;
    open[place(Mode::Window)] = None;
}

/// Acompanha um UAC do princípio ao fim. `false`: não há ajudante de UAC, segue-se o aviso de sempre;
/// no bloqueio isso acontece já com o canal dele aberto, para quem está autorizado não ser mandado
/// para casa.
pub(super) async fn session(inputs: &UnboundedSender<Input>) -> bool {
    let authorized = authorized("Controllers");
    if authorized.is_empty() {
        return false;
    }
    for _ in 0..16 {
        if let Some(pipe) = pipe::open(PIPE) {
            return carry(pipe, Mode::Prompt, authorized, inputs).await;
        }
        if open()[place(Mode::Lock)].is_some() {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

/// Os canais que o serviço mantém enquanto há razão para eles: o do ecrã bloqueado existe só com a
/// sessão bloqueada; o das janelas de administrador, só com uma em foco ou debaixo do cursor.
pub(super) async fn standing(mode: Mode, inputs: UnboundedSender<Input>) {
    let (list, name) = if mode == Mode::Lock { ("Lock", LOCK_PIPE) } else { ("Windows", WINDOW_PIPE) };
    while !inputs.is_closed() {
        let authorized = authorized(list);
        if authorized.is_empty() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        if let Some(pipe) = pipe::open(name) {
            carry(pipe, mode, authorized, &inputs).await;
        }
        // O bloqueio dura: não precisa de se procurar tão depressa.
        tokio::time::sleep(Duration::from_millis(if mode == Mode::Lock { 200 } else { 50 })).await;
    }
}

async fn carry(pipe: NamedPipeClient, mode: Mode, authorized: Vec<PublicKey>, inputs: &UnboundedSender<Input>) -> bool {
    let (mut from, mut to) = tokio::io::split(pipe);
    let mut challenge = vec![0; CHALLENGE_SIZE];
    if from.read_exact(&mut challenge).await.is_err() || Mode::of(&challenge) != Some(mode) {
        return false;
    }
    let (helper, mut waiting) = unbounded_channel::<Vec<u8>>();
    let place = place(mode);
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
