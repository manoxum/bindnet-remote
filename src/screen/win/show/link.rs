//! A conversa da janela com o agente: a mesma que a página do navegador tem, com o segredo de uso único.
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde_json::json;
use tokio_tungstenite::tungstenite::{self, Message, WebSocket, client::IntoClientRequest, protocol::Role};

use crate::wire::frames::VIEW;

const FASTEST: u32 = 60;
const SLOWEST: u32 = 15;

/// `http://127.0.0.1:porta/#segredo/título/project/monitor`, como o agente o escreve.
pub struct Target {
    host: String,
    secret: String,
    pub title: String,
    pub monitor: String,
}

impl Target {
    pub fn parse(address: &str) -> Option<Target> {
        let (host, parts) = address.strip_prefix("http://")?.split_once("/#")?;
        let mut parts = parts.split('/');
        let (secret, title) = (parts.next()?, decoded(parts.next()?)?);
        let monitor = decoded(parts.nth(1)?)?;
        Some(Target { host: host.into(), secret: secret.into(), title, monitor })
    }
}

/// O lado de quem envia; a leitura tem um fio só dela.
#[derive(Clone)]
pub struct Link {
    write: Arc<Mutex<WebSocket<TcpStream>>>,
    size: (u32, u32),
    fps: Arc<AtomicU32>,
}

impl Link {
    /// `size`: o do monitor, em píxeis.
    pub fn connect(target: &Target, size: (u32, u32)) -> Result<(Link, WebSocket<TcpStream>)> {
        let mut request = format!("ws://{}/{}", target.host, target.secret).into_client_request()?;
        request.headers_mut().insert("origin", format!("http://{}", target.host).parse()?);
        let stream = TcpStream::connect(&target.host).context("o agente não respondeu")?;
        stream.set_nodelay(true)?;
        let other = stream.try_clone()?;
        let (read, _) = tungstenite::client(request, stream).ok().context("o agente recusou a janela")?;
        let write = WebSocket::from_raw_socket(other, Role::Client, None);
        // Mais do que isto não se codifica bem; a placa amplia o resto.
        let width = size.0.min(1920);
        let size = (width, (u64::from(width) * u64::from(size.1) / u64::from(size.0.max(1))) as u32);
        Ok((Link { write: Arc::new(Mutex::new(write)), size, fps: Arc::new(AtomicU32::new(FASTEST)) }, read))
    }

    /// Sem ligação nada se faz: a leitura dá por isso e fecha a janela.
    pub fn send(&self, kind: u8, data: &[u8]) {
        let message = Message::Binary([&[kind][..], data].concat().into());
        let _ = self.write.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).send(message);
    }

    /// Pede a imagem e o som. `why` diz ao agente porque se recomeça.
    pub fn view(&self, why: Option<&str>) {
        let (width, height) = self.size;
        let asked =
            json!({ "width": width, "height": height, "fps": self.fps.load(Ordering::Relaxed), "audio": true, "extend": false, "pointer": true, "why": why });
        self.send(VIEW, asked.to_string().as_bytes());
    }

    /// Este computador não acompanha: os próximos pedidos são de metade das imagens.
    pub fn slower(&self) {
        self.fps.store((self.fps.load(Ordering::Relaxed) / 2).max(SLOWEST), Ordering::Relaxed);
    }

    /// A leitura acaba logo, e com ela os outros fios.
    pub fn close(&self) {
        let _ = self.write.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get_ref().shutdown(Shutdown::Both);
    }
}

/// `%XX` de volta a texto.
fn decoded(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend(part[2..].bytes());
    }
    String::from_utf8(bytes).ok()
}
