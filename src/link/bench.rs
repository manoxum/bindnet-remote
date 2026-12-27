//! Bancada de latência, em modo release. Não toca no rato nem no ecrã.
//!
//! `cargo test --release loopback_bench -- --ignored --nocapture`: os dois lados neste
//! computador, cada um no seu fio. `echo_bench` devolve cada MOTION a um cliente de fora
//! (chave [2; 32], acordo [1; 16]), com `adb reverse tcp:18999 tcp:18999` ou pela rede
//! (`BENCH_BIND=0.0.0.0:18999`).
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::{TcpListener, TcpStream};

use super::{Link, Medium};
use crate::net::listener::tune;
use crate::wire::conn::{self, Secret};
use crate::wire::frames::{CHUNK, HELLO, MOTION, VIDEO};

fn secret(issuer: bool) -> Secret {
    Secret { id: [1; 16], key: [2; 32], issuer }
}

/// Atende uma ligação e devolve o que chega: movimentos como estão, o resto só o cabeçalho.
async fn echo(stream: TcpStream) {
    tune(&stream);
    let (reader, writer, ..) = conn::accept(Box::new(stream), |_| Some(secret(false))).await.unwrap();
    let link: Arc<Link> = Link::new(Medium { kind: "network", name: "bancada".into() }, "bancada".into(), "bancada".into(), false);
    // O programa apresenta-se logo; o cliente espera por isso.
    link.send(HELLO, br#"{"name":"bancada","os":"linux","width":1,"height":1,"accepts":false}"#.to_vec());
    let back = link.clone();
    link.run(reader, writer, move |kind, mut data| {
        data.truncate(8);
        back.send(kind, data);
    })
    .await;
}

#[tokio::test]
#[ignore = "bancada manual: fica à espera de um cliente"]
async fn echo_bench() {
    let address = std::env::var("BENCH_BIND").unwrap_or_else(|_| "127.0.0.1:18999".into());
    let listener = TcpListener::bind(address).await.unwrap();
    loop {
        echo(listener.accept().await.unwrap().0).await;
    }
}

fn report(label: &str, took: &mut [f64]) {
    took.sort_by(f64::total_cmp);
    let at = |part: f64| took[((took.len() - 1) as f64 * part) as usize];
    println!("{label}: mediana {:.1} µs, p95 {:.1} µs, p99 {:.1} µs", at(0.5), at(0.95), at(0.99));
}

/// Quanto custa o programa sem cabo nenhum.
#[tokio::test]
#[ignore = "bancada manual: imprime tempos"]
async fn loopback_bench() {
    let (tell, address) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            tell.send(listener.local_addr().unwrap()).unwrap();
            echo(listener.accept().await.unwrap().0).await;
        });
    });

    let stream = TcpStream::connect(address.recv().unwrap()).await.unwrap();
    tune(&stream);
    let (mut back, mut send) = conn::dial(Box::new(stream), conn::NETWORK, &secret(true)).await.unwrap();
    for (label, kind, size, gap, count) in [
        ("aquecimento", MOTION, 8, 0, 3000),
        ("movimento seguido", MOTION, 8, 0, 20000),
        ("movimento a 1 ms", MOTION, 8, 1, 1500),
        ("movimento a 8 ms", MOTION, 8, 8, 400),
        ("imagem de 40 KiB a 16 ms", VIDEO, 40 << 10, 16, 200),
        ("imagem de 300 KiB a 16 ms", VIDEO, 300 << 10, 16, 200),
        ("bloco de 64 KiB seguido", CHUNK, 64 << 10, 0, 3000),
    ] {
        let data = vec![7; size];
        let mut took = Vec::with_capacity(count);
        while took.len() < count {
            if gap > 0 {
                tokio::time::sleep(Duration::from_millis(gap)).await;
            }
            let start = Instant::now();
            send.write(kind, &data).await.unwrap();
            while back.read().await.unwrap().0 != kind {}
            took.push(start.elapsed().as_secs_f64() * 1e6);
        }
        report(label, &mut took);
    }
}
