//! No GNOME: a origem é uma janela GTK mínima que a extensão põe debaixo do ponteiro; o botão que o
//! agente injeta cai nela e o GTK começa o arrasto. Só quando ela diz que tem o ponteiro é que se
//! carrega, para nunca carregar no que a pessoa tiver aberto.
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::sleep;

use crate::appwindow::linux::strip;
use crate::dropzone::Aim;
use crate::input::{Act, keys};

const SCRIPT: &str = include_str!("source.py");
const PYTHON: &str = "/usr/bin/python3";
const APPEARS: Duration = Duration::from_secs(2);
/// Depois de largado, o programa de destino ainda lê os dados daqui.
const LONGEST: Duration = Duration::from_secs(90);

pub async fn prepare(files: Vec<PathBuf>) -> bool {
    let mut program = Command::new(PYTHON);
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    program.env("BINDNET_SOURCE", serde_json::to_string(&files).unwrap_or_default());
    program.env("BINDNET_SOURCE_OWN", if crate::clipboard::files::store::own(&files) { "1" } else { "0" });
    let Ok(mut child) = program.spawn() else { return false };
    let (Some(pid), Some(said)) = (child.id(), child.stdout.take()) else { return false };
    strip::under_pointer(pid);
    let mut line = String::new();
    let shown = tokio::time::timeout(APPEARS, BufReader::new(said).read_line(&mut line)).await.is_ok_and(|read| read.is_ok()) && line.trim() == "ready";
    // A última pergunta antes do botão: a janela de cima, no ponteiro, é mesmo a nossa?
    let ready = shown && strip::over(pid).await;
    if ready {
        tokio::spawn(async move { tokio::time::timeout(LONGEST, child.wait()).await.is_ok() });
    }
    ready
}

/// O botão injetado, que se solta sempre, seja como for que se saia.
struct Held(UnboundedSender<Act>);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.send(Act::Button(keys::LEFT_BUTTON, false));
    }
}

/// O arrasto verdadeiro para a aplicação em cima da qual se largou a referência. A extensão confirma,
/// antes de carregar e antes de largar, que o ponteiro e a janela são os mesmos e o ecrã está livre.
pub async fn deliver(files: Vec<PathBuf>, aim: Aim, acts: UnboundedSender<Act>) -> Result<(), &'static str> {
    if !strip::aim(aim.window, false).await {
        return Err("o sítio onde se largou mudou, há um botão premido, o ecrã está bloqueado ou é de administrador (ou a extensão é antiga)");
    }
    if !prepare(files).await {
        return Err("a origem do arrasto não ficou debaixo do ponteiro");
    }
    let held = Held(acts.clone());
    let _ = acts.send(Act::Button(keys::LEFT_BUTTON, true));
    // O GTK só começa o arrasto quando o ponteiro anda; a origem deixa então de o apanhar.
    for (step, pause) in [(16.0, 200), (-16.0, 200), (1.0, 80), (-1.0, 150)] {
        let _ = acts.send(Act::Motion(step, 0.0));
        sleep(Duration::from_millis(pause)).await;
    }
    let good = strip::aim(aim.window, true).await;
    if !good {
        for down in [true, false] {
            let _ = acts.send(Act::Key(keys::ESCAPE, down));
        }
        sleep(Duration::from_millis(100)).await;
    }
    drop(held);
    good.then_some(()).ok_or("o sítio mudou a meio: arrasto cancelado, os ficheiros ficam nas Transferências")
}
