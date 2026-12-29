//! No Wayland, um programa sem janela só chega à área de transferência pelo XWayland, que o
//! sistema mantém igual (`xclip`); o `wl-clipboard` é a segunda escolha.
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

use crate::phone::adb::command;
use crate::wire::frames::MAX_CLIPBOARD;

const PATIENCE: Duration = Duration::from_secs(2);
const TEXT: &str = "UTF8_STRING";
/// O que se guarda para repor, do mais específico para o mais simples.
const KINDS: [&str; 4] = ["x-special/gnome-copied-files", "text/uri-list", "image/png", TEXT];

/// `clipboard` é o que se copiou; `primary` o que está selecionado, que os terminais colam.
fn tools(selection: &str, write: bool, kind: &str) -> [Command; 2] {
    let (mut x11, mut wayland) = (command("xclip"), command(if write { "wl-copy" } else { "wl-paste" }));
    x11.args(["-selection", selection, if write { "-i" } else { "-o" }, "-t", kind]);
    wayland.args(["--type", if kind == TEXT { "text/plain;charset=utf-8" } else { kind }]);
    if !write {
        wayland.arg("--no-newline");
    }
    if selection == "primary" {
        wayland.arg("--primary");
    }
    [x11, wayland]
}

/// Com quem se lê. No GNOME o `wl-paste` abre uma janela invisível que rouba o foco: a janela «Ver
/// ecrã» recuperava-o, pedia de novo a área de transferência e os navegadores tremiam sem parar.
/// Havendo `xclip` e XWayland, a resposta dele é a resposta.
fn readers(kind: &str, x11: bool) -> impl Iterator<Item = Command> {
    tools("clipboard", false, kind).into_iter().take(if x11 { 1 } else { 2 })
}

fn has_x11() -> bool {
    std::env::var_os("DISPLAY").is_some() && std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("xclip").is_file()))
}

pub(super) async fn get(kind: &str) -> Option<Vec<u8>> {
    for mut tool in readers(kind, has_x11()) {
        if let Ok(Ok(done)) = timeout(PATIENCE, tool.output()).await
            && done.status.success()
        {
            return Some(done.stdout).filter(|data| !data.is_empty());
        }
    }
    None
}

/// O que as ferramentas dizem quando não há nada copiado: não é uma falha.
const EMPTY: [&str; 3] = ["target TARGETS not available", "Nothing is copied", "No selection"];

/// A lista dos tipos copiados; vazia se não há nada, `None` se não se conseguiu saber.
pub(super) async fn targets() -> Option<Vec<u8>> {
    listed(readers("TARGETS", has_x11())).await
}

async fn listed(tools: impl IntoIterator<Item = Command>) -> Option<Vec<u8>> {
    let mut empty = false;
    for mut tool in tools {
        if let Ok(Ok(done)) = timeout(PATIENCE, tool.output()).await {
            if done.status.success() {
                return Some(done.stdout);
            }
            let said = String::from_utf8_lossy(&done.stderr);
            empty |= EMPTY.iter().any(|text| said.contains(text));
        }
    }
    empty.then(Vec::new)
}

pub(super) async fn put(selection: &str, kind: &str, data: &[u8]) {
    for mut tool in tools(selection, true, kind) {
        // Fica a servir o conteúdo até outro programa copiar: não pode morrer connosco.
        let Ok(mut child) = tool.stdin(Stdio::piped()).stdout(Stdio::null()).kill_on_drop(false).spawn() else { continue };
        let Some(mut input) = child.stdin.take() else { continue };
        let written = input.write_all(data).await;
        drop(input);
        if written.is_ok() && matches!(timeout(PATIENCE, child.wait()).await, Ok(Ok(status)) if status.success()) {
            return;
        }
    }
}

/// `None` se está vazia, não é texto ou é grande demais.
pub async fn read() -> Option<String> {
    get(TEXT).await.and_then(|data| String::from_utf8(data).ok()).filter(|text| text.len() <= MAX_CLIPBOARD)
}

pub async fn write(text: &str) {
    put("clipboard", TEXT, text.as_bytes()).await;
}

/// O que a pessoa tinha copiado, enquanto se usa a área de transferência para escrever.
pub struct Loan(Option<(&'static str, Vec<u8>)>);

pub async fn lend(text: &str) -> Loan {
    let offered = get("TARGETS").await.map(|list| String::from_utf8_lossy(&list).into_owned()).unwrap_or_default();
    let mut before = None;
    if let Some(kind) = KINDS.into_iter().find(|kind| offered.lines().any(|line| line == *kind)) {
        before = get(kind).await.map(|data| (kind, data));
    }
    tokio::join!(put("primary", TEXT, text.as_bytes()), put("clipboard", TEXT, text.as_bytes()));
    Loan(before)
}

impl Loan {
    pub async fn give_back(self) {
        if let Some((kind, data)) = self.0 {
            put("clipboard", kind, &data).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(script: &str) -> Command {
        let mut tool = Command::new("sh");
        tool.args(["-c", script]);
        tool
    }

    #[tokio::test]
    async fn an_empty_clipboard_is_not_a_failure() {
        for said in EMPTY {
            let empty = format!("echo '{said}' >&2; exit 1");
            assert_eq!(listed([tool("exit 1"), tool(&empty)]).await, Some(vec![]), "{said}");
        }
        let empty = "echo 'Nothing is copied' >&2; exit 1";
        assert_eq!(listed([tool(empty), tool("printf UTF8_STRING")]).await, Some(b"UTF8_STRING".to_vec()));
        assert_eq!(listed([tool("echo \"Can't open display\" >&2; exit 1"), tool("exit 1")]).await, None);
    }
}
