//! Um pedido ao servidor local: a página, a ligação da janela ou um ficheiro largado nela.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, ensure};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedSender, channel};
use tokio_tungstenite::tungstenite::{Bytes, Message, handshake::derive_accept_key, protocol::Role};

use super::{Event, PAGE, Screen, Tickets, WAITING, upload};

pub fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().filter_map(|line| line.split_once(':')).find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim())
}

pub async fn answer(mut stream: TcpStream, port: u16, tickets: Tickets, grants: upload::Grants, events: UnboundedSender<Event>) -> Result<()> {
    stream.set_nodelay(true)?;
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") {
        ensure!(head.len() < 16 << 10, "pedido grande demais");
        head.push(stream.read_u8().await?);
    }
    let head = String::from_utf8(head)?;
    let own = format!("127.0.0.1:{port}");
    // Outra página, mesmo com um nome que aponte para aqui, não entra.
    ensure!(header(&head, "host") == Some(&own), "origem estranha");
    let path = head.split(' ').nth(1).unwrap_or_default();
    if head.starts_with("POST ") {
        ensure!(header(&head, "origin") == Some(&format!("http://{own}")), "origem estranha");
        return upload::receive(stream, &head, path, &grants, &events).await;
    }
    let Some(key) = header(&head, "sec-websocket-key") else {
        let (status, body) = if path == "/" { ("200 OK", PAGE) } else { ("404 Not Found", "") };
        let policy = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self' ws:";
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {policy}\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        return Ok(stream.write_all(reply.as_bytes()).await?);
    };
    ensure!(header(&head, "origin") == Some(&format!("http://{own}")), "origem estranha");
    let ticket = tickets.lock().unwrap().remove(path.trim_start_matches('/'));
    let node = ticket.filter(|(_, until)| *until > tokio::time::Instant::now()).map(|(node, _)| node).context("esta janela já não é válida")?;
    let accept = derive_accept_key(key.as_bytes());
    let reply = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n");
    stream.write_all(reply.as_bytes()).await?;
    window(stream, node, grants, events).await
}

async fn window(stream: TcpStream, node: String, grants: upload::Grants, events: UnboundedSender<Event>) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let window = NEXT.fetch_add(1, Ordering::Relaxed);
    let socket = tokio_tungstenite::WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
    let (mut write, mut read) = socket.split();
    let (frames, mut waiting) = channel(WAITING);
    let stuck = Arc::new(Notify::new());
    let screen = Screen { frames, stuck: stuck.clone() };
    events.send(Event::Opened { node: node.clone(), window, screen })?;
    let send = async {
        while let Some(message) = waiting.recv().await {
            if write.send(message).await.is_err() {
                return;
            }
        }
    };
    let receive = async {
        while let Some(Ok(message)) = read.next().await {
            if let Message::Binary(data) = message
                && let Some((&kind, data)) = Bytes::as_ref(&data).split_first()
            {
                let _ = events.send(Event::Frame { node: node.clone(), kind, data: data.to_vec() });
            }
        }
    };
    tokio::select! { _ = send => {}, _ = receive => {}, _ = stuck.notified() => {} }
    upload::revoke(&grants, window);
    events.send(Event::Closed { node, window })?;
    Ok(())
}
