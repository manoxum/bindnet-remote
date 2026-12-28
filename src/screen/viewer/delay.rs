//! Quanto uma largada grande atrasa um gesto da janela:
//! `cargo test --release drop_delays_gestures -- --ignored --nocapture`.
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::unbounded_channel;
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest};

use super::*;

thread_local! { static URL: RefCell<String> = const { RefCell::new(String::new()) }; }
const FILES: usize = 6;

#[tokio::test]
#[ignore = "mede tempo: imprime o atraso dos gestos"]
async fn drop_delays_gestures() {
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
    let (address, ticket) = (address.to_string(), hash.split('/').next().unwrap().to_string());
    let (epoch, during, stop) = (Instant::now(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    // A janela: um gesto a cada 2 ms, de um fio próprio, como o navegador.
    let (to, stopped) = (address.clone(), stop.clone());
    let pointer = std::thread::spawn(move || {
        let mut request = format!("ws://{to}/{ticket}").into_client_request().unwrap();
        request.headers_mut().insert("origin", format!("http://{to}").parse().unwrap());
        let (mut socket, _) = tungstenite::client(request, TcpStream::connect(&to).unwrap()).unwrap();
        while !stopped.load(Ordering::Relaxed) {
            let mut frame = vec![45];
            frame.extend((epoch.elapsed().as_nanos() as u64).to_be_bytes());
            socket.send(Message::Binary(frame.into())).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let Some(Event::Opened { window, screen: _screen, .. }) = waiting.recv().await else { panic!("a janela não abriu") };
    let dir = std::env::temp_dir().join(format!("bindnet-atraso-{}", std::process::id()));
    let secret = viewer.allow_drop("nó", window, dir.clone()).unwrap();
    let (to, busy, done) = (address.clone(), during.clone(), stop.clone());
    let upload = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        let chunk = vec![7u8; 64 << 10];
        let mut took = Duration::ZERO;
        for _ in 0..FILES {
            let mut stream = TcpStream::connect(&to).unwrap();
            let size = upload::MAX_SIZE;
            let head = format!("POST /drop/{secret} HTTP/1.1\r\nHost: {to}\r\nOrigin: http://{to}\r\nX-Name: a\r\nContent-Length: {size}\r\n\r\n");
            let began = Instant::now();
            busy.store(true, Ordering::Relaxed);
            stream.write_all(head.as_bytes()).unwrap();
            for _ in 0..size / chunk.len() as u64 {
                stream.write_all(&chunk).unwrap();
            }
            let mut reply = String::new();
            let _ = stream.read_to_string(&mut reply);
            busy.store(false, Ordering::Relaxed);
            took += began.elapsed();
            assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
            std::thread::sleep(Duration::from_millis(200));
        }
        done.store(true, Ordering::Relaxed);
        took / FILES as u32
    });
    let (mut alone, mut with) = (vec![], vec![]);
    while !stop.load(Ordering::Relaxed) {
        match waiting.recv().await {
            Some(Event::Frame { data, .. }) => {
                let delay = epoch.elapsed() - Duration::from_nanos(u64::from_be_bytes(data.try_into().unwrap()));
                if during.load(Ordering::Relaxed) { with.push(delay) } else { alone.push(delay) }
            }
            Some(Event::Dropped(dropped)) => dropped.answer.send(Ok(())).unwrap(),
            _ => {}
        }
    }
    pointer.join().unwrap();
    println!("cada ficheiro de 128 MB: {:?}", upload.join().unwrap());
    for (name, mut delays) in [("sem largada", alone), ("com largada", with)] {
        delays.sort();
        let at = |part: usize| delays[(delays.len() - 1) * part / 100];
        println!("{name}: {} gestos, p50 {:?}, p95 {:?}, p99 {:?}, máximo {:?}", delays.len(), at(50), at(95), at(99), at(100));
    }
    let _ = std::fs::remove_dir_all(dir);
}
