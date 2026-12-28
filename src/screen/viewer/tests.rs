use std::cell::RefCell;

use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::*;

thread_local! { static URL: RefCell<String> = const { RefCell::new(String::new()) }; }

/// Um visor com uma janela aberta que pode enviar: porta, segredo, janela e o que sai dela.
async fn open(dir: std::path::PathBuf) -> (Viewer, String, String, u64, UnboundedReceiver<Event>, impl Sized) {
    let (events, mut waiting) = unbounded_channel();
    let viewer = Viewer::start(events, |url| {
        URL.set(url.into());
        Ok(())
    })
    .await
    .unwrap();
    viewer.open("nó", "Outro", false).unwrap();
    let url = URL.take();
    let (address, hash) = url.strip_prefix("http://").unwrap().split_once("/#").unwrap();
    let mut request = format!("ws://{address}/{}", hash.split('/').next().unwrap()).into_client_request().unwrap();
    request.headers_mut().insert("origin", format!("http://{address}").parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::client_async(request, TcpStream::connect(address).await.unwrap()).await.unwrap();
    let Some(Event::Opened { window, screen, .. }) = waiting.recv().await else { panic!("a janela não abriu") };
    let secret = viewer.allow_drop("nó", window, dir).unwrap();
    let socket = tokio::spawn(async move { while socket.next().await.is_some() {} });
    struct Close(tokio::task::JoinHandle<()>);
    impl Drop for Close {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    (viewer, address.into(), secret, window, waiting, (Close(socket), screen))
}

async fn post(address: &str, origin: &str, secret: &str, length: u64, body: &[u8]) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let head =
        format!("POST /drop/{secret} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nX-Name: ..%2F%C3%A7%20a.txt\r\nContent-Length: {length}\r\n\r\n");
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply).await;
    reply
}

#[tokio::test]
async fn only_the_open_window_leaves_files() {
    let dir = std::env::temp_dir().join(format!("bindnet-drop-{}", std::process::id()));
    let (_viewer, address, secret, _, mut waiting, window) = open(dir.clone()).await;
    let own = format!("http://{address}");
    assert_eq!(post(&address, "http://outra.example", &secret, 3, b"abc").await, "");
    assert!(post(&address, &own, "errado", 0, b"").await.starts_with("HTTP/1.1 403"));
    let big = post(&address, &own, &secret, upload::MAX_SIZE + 1, b"").await;
    assert!(big.starts_with("HTTP/1.1 413"), "{big:?}");
    let sent = {
        let (address, own, secret) = (address.clone(), own.clone(), secret.clone());
        tokio::spawn(async move { post(&address, &own, &secret, 3, b"abc").await })
    };
    let Some(Event::Dropped(dropped)) = waiting.recv().await else { panic!("não chegou") };
    assert_eq!(dropped.name, "ç a.txt");
    let path = dropped.file.0.clone();
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(post(&address, &own, &secret, 1, b"").await.starts_with("HTTP/1.1 429"));
    dropped.answer.send(Ok(())).unwrap();
    drop(dropped.file);
    assert!(sent.await.unwrap().starts_with("HTTP/1.1 200"));
    assert!(!path.exists());
    // Fechada a janela, o segredo deixa de valer.
    drop(window);
    while !matches!(waiting.recv().await, Some(Event::Closed { .. })) {}
    assert!(post(&address, &own, &secret, 3, b"").await.starts_with("HTTP/1.1 403"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(start_paused = true)]
async fn the_window_secret_expires_if_nobody_connects() {
    let (events, _waiting) = unbounded_channel();
    let viewer = Viewer::start(events, |url| {
        URL.set(url.into());
        Ok(())
    })
    .await
    .unwrap();
    viewer.open("nó", "Outro", false).unwrap();
    assert_eq!(viewer.tickets.lock().unwrap().len(), 1);
    tokio::time::advance(TICKET_LIFE).await;
    viewer.open("nó", "Outro", false).unwrap();
    assert_eq!(viewer.tickets.lock().unwrap().len(), 1, "o que passou do prazo sai");
    let url = URL.take();
    let (address, hash) = url.strip_prefix("http://").unwrap().split_once("/#").unwrap();
    tokio::time::advance(TICKET_LIFE).await;
    let mut request = format!("ws://{address}/{}", hash.split('/').next().unwrap()).into_client_request().unwrap();
    request.headers_mut().insert("origin", format!("http://{address}").parse().unwrap());
    assert!(tokio_tungstenite::client_async(request, TcpStream::connect(address).await.unwrap()).await.is_err());
}
