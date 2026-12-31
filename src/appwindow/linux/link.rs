//! O socket onde a extensão do GNOME se liga. Fica na pasta privada da sessão, e só se atende o
//! `gnome-shell` desta pessoa.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc::unbounded_channel;

use super::events::heard;
use super::{State, lost, state};
use crate::appwindow::log::note;

const SHELL: &str = "/usr/bin/gnome-shell";
const LONGEST_LINE: u64 = 4096;

pub fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("bindnet-window.sock"))
}

pub async fn serve(path: PathBuf) {
    match bind(&path) {
        Ok(listener) => loop {
            let Ok((link, _)) = listener.accept().await else { return };
            if is_shell(&link) {
                note("extensão do GNOME ligada");
                talk(link).await;
                note("extensão do GNOME desligada");
            } else {
                note("ligação recusada ao socket da extensão: não é o gnome-shell desta pessoa");
            }
        },
        Err(problem) => eprintln!("a extensão do GNOME não vai poder passar janelas: {problem:#}"),
    }
}

fn bind(path: &Path) -> Result<UnixListener> {
    let _ = std::fs::remove_file(path);
    UnixListener::bind(path).context("o socket da sessão não abriu")
}

fn is_shell(link: &UnixStream) -> bool {
    // SAFETY: só uma pergunta.
    let me = unsafe { libc::geteuid() };
    let Ok(peer) = link.peer_cred() else { return false };
    peer.uid() == me && peer.pid().and_then(|pid| std::fs::read_link(format!("/proc/{pid}/exe")).ok()).is_some_and(|exe| exe == Path::new(SHELL))
}

async fn talk(link: UnixStream) {
    let (read, mut write) = link.into_split();
    let (send, mut orders) = unbounded_channel::<String>();
    super::pointer::greet(&send);
    crate::appwindow::doors::greet(&send);
    // O que a extensão sabe fazer só o diz ao responder a `held`: sem perguntar já, um nó que
    // arrastasse para cá antes de o rato daqui bater numa borda era recusado. Sem lado, nada mais sai.
    let _ = send.send(r#"{"c":"held","side":""}"#.into());
    state().shell = Some(send);
    let writing = tokio::spawn(async move {
        while let Some(order) = orders.recv().await {
            if write.write_all(format!("{order}\n").as_bytes()).await.is_err() {
                return;
            }
        }
    });
    let mut lines = BufReader::new(read);
    let mut line = String::new();
    loop {
        line.clear();
        match (&mut lines).take(LONGEST_LINE).read_line(&mut line).await {
            Ok(length) if length > 0 && line.ends_with('\n') => heard(line.trim_end()),
            _ => break,
        }
    }
    writing.abort();
    crate::appwindow::doors::gone();
    super::pointer::drag_forgotten();
    // Extensão desligada (também com o ecrã bloqueado): a janela volta a ser só daqui.
    let shared = state().shared.as_ref().map(|shared| shared.view.id);
    if let Some(window) = shared {
        lost(window);
    }
    let State { shell, dragging, moving, .. } = &mut *state();
    (*shell, *moving) = (None, None);
    dragging.send_replace(false);
}
