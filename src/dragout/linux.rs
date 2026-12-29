//! No GNOME: a origem é uma janela GTK mínima que a extensão põe debaixo do ponteiro; o botão que o
//! agente injeta cai nela e o GTK começa o arrasto. Só quando ela diz que tem o ponteiro é que se
//! carrega, para nunca carregar no que a pessoa tiver aberto.
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::appwindow::linux::strip;

const SCRIPT: &str = include_str!("source.py");
const PYTHON: &str = "/usr/bin/python3";
const APPEARS: Duration = Duration::from_secs(2);
/// Depois de largado, o programa de destino ainda lê os dados daqui.
const LONGEST: Duration = Duration::from_secs(90);

pub async fn prepare(files: Vec<PathBuf>) -> bool {
    let mut program = Command::new(PYTHON);
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    program.env("BINDNET_SOURCE", serde_json::to_string(&files).unwrap_or_default());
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
