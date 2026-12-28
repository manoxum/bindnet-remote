//! Ficheiros largados numa janela: a página manda cada um por POST ao servidor local, que o guarda
//! numa pasta privada e o entrega ao centro. Nunca passam pelo WebSocket nem pela fila dos gestos.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Result, ensure};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::serve::header;
use super::{Event, Viewer};

/// Entre o agente e a janela: o segredo de envio, e quanto já seguiu (0 a 100).
pub const DROP_KEY: u8 = 128;
pub const DROP_SENT: u8 = 129;
/// O limite da caixa de entrada do outro lado.
pub const MAX_SIZE: u64 = 128 << 20;

/// O ficheiro de passagem, que se apaga quando se larga.
pub struct Staged(pub PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Dropped {
    pub node: String,
    pub window: u64,
    pub name: String,
    pub file: Staged,
    /// O que se responde à página.
    pub answer: oneshot::Sender<Result<(), String>>,
}

#[derive(Clone)]
pub struct Grant {
    node: String,
    window: u64,
    dir: PathBuf,
    /// Um ficheiro de cada vez por janela.
    busy: Arc<tokio::sync::Mutex<()>>,
}

pub type Grants = Arc<Mutex<HashMap<String, Grant>>>;

pub fn secret() -> Result<String> {
    let mut secret = [0; 24];
    getrandom::fill(&mut secret).map_err(|problem| anyhow::anyhow!("{problem}"))?;
    Ok(secret.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn revoke(grants: &Grants, window: u64) {
    grants.lock().unwrap().retain(|_, grant| grant.window != window);
}

impl Viewer {
    /// Deixa a janela `window` entregar ficheiros para `node`; devolve o segredo que ela usa.
    pub fn allow_drop(&self, node: &str, window: u64, dir: PathBuf) -> Result<String> {
        let secret = secret()?;
        let grant = Grant { node: node.into(), window, dir, busy: Arc::default() };
        self.grants.lock().unwrap().insert(secret.clone(), grant);
        Ok(secret)
    }
}

pub async fn receive(mut stream: TcpStream, head: &str, path: &str, grants: &Grants, events: &UnboundedSender<Event>) -> Result<()> {
    let secret = path.strip_prefix("/drop/").unwrap_or_default().to_string();
    let Some(grant) = grants.lock().unwrap().get(&secret).cloned() else {
        return reply(stream, "403 Forbidden", "esta janela já não pode enviar").await;
    };
    let size: u64 = header(head, "content-length").and_then(|size| size.parse().ok()).unwrap_or(0);
    if size == 0 || size > MAX_SIZE || header(head, "transfer-encoding").is_some() {
        return reply(stream, "413 Content Too Large", "o ficheiro está vazio ou passa do limite de 128 MB").await;
    }
    let Ok(_turn) = grant.busy.clone().try_lock_owned() else {
        return reply(stream, "429 Too Many Requests", "já está um ficheiro a seguir desta janela").await;
    };
    let name = name(header(head, "x-name").unwrap_or_default());
    let file = match store(&mut stream, grant.dir, size).await {
        Ok(file) => file,
        Err(_) => return reply(stream, "507 Insufficient Storage", "não foi possível guardar o ficheiro de passagem").await,
    };
    if !grants.lock().unwrap().contains_key(&secret) {
        return reply(stream, "403 Forbidden", "a janela fechou").await;
    }
    let (answer, answered) = oneshot::channel();
    events.send(Event::Dropped(Box::new(Dropped { node: grant.node, window: grant.window, name, file, answer })))?;
    match answered.await {
        Ok(Ok(())) => reply(stream, "200 OK", "").await,
        Ok(Err(problem)) => reply(stream, "409 Conflict", &problem).await,
        Err(_) => reply(stream, "409 Conflict", "o envio foi interrompido").await,
    }
}

async fn store(stream: &mut TcpStream, dir: PathBuf, size: u64) -> Result<Staged> {
    let mut folder = tokio::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    folder.mode(0o700);
    folder.create(&dir).await?;
    ensure!(crate::clipboard::files::room::fits(&dir, size), "disco cheio");
    let path = dir.join(secret()?);
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path).await?;
    let staged = Staged(path);
    let copied = tokio::io::copy(&mut stream.take(size), &mut file).await?;
    ensure!(copied == size, "o envio parou a meio");
    file.flush().await?;
    Ok(staged)
}

/// Só o nome, sem caminhos nem carateres de controlo; a página manda-o com `encodeURIComponent`.
fn name(encoded: &str) -> String {
    let (mut bytes, mut rest) = (vec![], encoded.as_bytes());
    while let Some((&first, after)) = rest.split_first() {
        let code = (first == b'%').then(|| after.get(..2)).flatten();
        match code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()) {
            Some(byte) => (bytes.push(byte), rest = &after[2..]),
            None => (bytes.push(first), rest = after),
        };
    }
    let text = String::from_utf8_lossy(&bytes);
    let name: String = text.rsplit(['/', '\\']).next().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
    if name.trim_matches(['.', ' ']).is_empty() { "ficheiro".into() } else { name }
}

async fn reply(mut stream: TcpStream, status: &str, body: &str) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(format!("{head}{body}").as_bytes()).await?;
    Ok(())
}
