//! No Linux: o Python da distribuição lê a miniatura que o Ficheiros já fez (imagem, vídeo, PDF) ou
//! reduz a imagem, e desenha o ícone da aplicação.
use std::process::Stdio;

use tokio::process::Command;

use super::{Preview, Source};

const SCRIPT: &str = include_str!("preview.py");

pub async fn of(source: Source) -> Option<Preview> {
    let mut program = Command::new("/usr/bin/python3");
    program.args(["-I", "-c", SCRIPT]);
    match source {
        Source::File(path) => program.arg("file").arg(path),
        Source::Window(window) => program.arg("icon").arg(crate::appwindow::linux::lift::icon(window)?),
    };
    let done = program.stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output().await.ok()?;
    Preview::read(&done.stdout)
}
