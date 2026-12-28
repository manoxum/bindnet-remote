//! No Windows é a lista de ficheiros largados (CF_HDROP), pelo PowerShell. Os caminhos vão
//! sempre pela entrada, nunca dentro do guião.
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

use super::Copied;
use crate::clipboard::windows::powershell;
use crate::wire::frames::MAX_CLIPBOARD;

const PATIENCE: Duration = Duration::from_secs(4);
const READ: &str = "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);$f=Get-Clipboard -Format FileDropList;\
    if($f){[Console]::Out.Write('F'+[char]10+(($f|%{$_.FullName}) -join [char]10))}else{[Console]::Out.Write('T'+[char]10+(Get-Clipboard -Raw))}";
const WRITE: &str = "[Console]::InputEncoding=[Text.UTF8Encoding]::new($false);\
    Set-Clipboard -LiteralPath ([Console]::In.ReadToEnd().Split([char]10,[StringSplitOptions]::RemoveEmptyEntries))";

/// Um só processo para os dois: abrir o PowerShell é o que demora.
pub async fn read_any() -> Option<Copied> {
    let done = timeout(PATIENCE, powershell(READ).output()).await.ok()?.ok().filter(|done| done.status.success())?;
    let text = String::from_utf8(done.stdout).ok()?;
    let (kind, rest) = text.split_once('\n')?;
    match kind {
        "F" => Some(Copied::Files(rest.split('\n').filter(|line| !line.is_empty()).map(PathBuf::from).collect())),
        _ if rest.is_empty() || rest.len() > MAX_CLIPBOARD => Some(Copied::Other(rest.len().to_string())),
        _ => Some(Copied::Text(rest.into())),
    }
}

pub async fn write(paths: &[PathBuf]) {
    let list: Vec<&str> = paths.iter().filter_map(|path| path.to_str()).collect();
    let Ok(mut child) = powershell(WRITE).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else { return };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(list.join("\n").as_bytes()).await;
    }
    let _ = timeout(PATIENCE, child.wait()).await;
}
