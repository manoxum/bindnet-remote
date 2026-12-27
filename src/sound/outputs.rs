//! As saídas de som deste computador.
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{sleep, timeout};

use super::card::PREFIX;
use crate::phone::adb::command;

/// Ligar uns auscultadores dá vários avisos seguidos: lê-se uma vez no fim.
const SETTLE: Duration = Duration::from_millis(300);
const RETRY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Output {
    /// Nome interno, sempre o mesmo para a mesma saída.
    pub id: String,
    pub name: String,
}

/// O que o sistema tem agora: as saídas deste computador e a que está em uso (pode ser um nó).
#[derive(Debug, Default)]
pub struct Found {
    pub outputs: Vec<Output>,
    pub current: String,
}

/// Conta as saídas de agora e cada vez que uma entra, sai ou passa a ser a usada, até ninguém querer saber.
pub async fn watch(tell: UnboundedSender<Found>) {
    while tell.send(find().await).is_ok() {
        let Ok(mut events) = pactl(&["subscribe"]).spawn() else { return };
        let Some(stdout) = events.stdout.take() else { return };
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if !changes(&line) {
                continue;
            }
            while timeout(SETTLE, lines.next_line()).await.is_ok_and(|line| matches!(line, Ok(Some(_)))) {}
            if tell.send(find().await).is_err() {
                return;
            }
        }
        // O servidor de som recomeçou, ou não há nenhum.
        sleep(RETRY).await;
    }
}

/// Mudar o volume também avisa, mas não muda a lista.
fn changes(event: &str) -> bool {
    event.contains(" on server") || event.contains(" on sink #") && !event.contains("'change'")
}

async fn find() -> Found {
    let current = pactl(&["get-default-sink"]).output().await.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    Found { outputs: list().await, current: current.unwrap_or_default() }
}

async fn list() -> Vec<Output> {
    let read = pactl(&["-f", "json", "list", "sinks"]).output().await;
    read.map(|output| parse(&output.stdout)).unwrap_or_default()
}

/// As placas que são outros nós não contam como saídas deste computador.
fn parse(json: &[u8]) -> Vec<Output> {
    let sinks: Vec<serde_json::Value> = serde_json::from_slice(json).unwrap_or_default();
    let text = |sink: &serde_json::Value, field: &str| sink[field].as_str().unwrap_or_default().to_string();
    sinks
        .iter()
        .map(|sink| Output { id: text(sink, "name"), name: text(sink, "description") })
        .filter(|output| !output.id.is_empty() && !output.id.starts_with(PREFIX))
        .collect()
}

pub(super) fn pactl(args: &[&str]) -> Command {
    let mut pactl = command("pactl");
    pactl.env("LC_ALL", "C.UTF-8").args(args);
    pactl
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_real_outputs() {
        let json = r#"[{"name":"alsa_output.x","description":"Altifalante"},{"name":"bindnet.a1","description":"TCL (Bindnet)"},{"description":"?"}]"#;
        assert_eq!(parse(json.as_bytes()), [Output { id: "alsa_output.x".into(), name: "Altifalante".into() }]);
        assert!(parse(b"sem servidor").is_empty());
        assert!(changes("Event 'new' on sink #61") && changes("Event 'remove' on sink #61") && changes("Event 'change' on server"));
        assert!(!changes("Event 'change' on sink #61") && !changes("Event 'new' on sink-input #9"));
    }
}
