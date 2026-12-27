//! O que o programa acrescenta: dois processos neste computador, como no uso, com sockets verdadeiros
//! e nenhuma rede pelo meio. `cargo test --release udp::bench::turns::loopback::loopback -- --ignored --nocapture --exact`.
use std::process::{Command, Stdio};
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::time::sleep;

use super::{Load, answer, end, measure};
use crate::link::Session;
use crate::udp::tests::{side, until};

const LASTS: Duration = Duration::from_secs(10);
const LOAD: Load = Load { picture: 20.0, files: 100.0 };
/// Um rato a 125 por segundo: entre dois movimentos o processador adormece, e acordá-lo também conta.
const MOUSE: Duration = Duration::from_millis(8);

/// O outro processo.
#[tokio::test]
#[ignore = "lançado pela bancada ao lado"]
async fn peer() {
    let (Ok(address), Ok(udp)) = (std::env::var("BENCH_PEER"), std::env::var("BENCH_UDP")) else { return };
    bindnet_p2p::home::start();
    let (inbox, ears) = end(false);
    let (links, inbox, _) = side(TcpStream::connect(address).await.unwrap(), true, true, udp == "1", inbox);
    inbox.on(&links);
    answer(links, ears, LOAD).await;
}

#[tokio::test]
#[ignore = "bancada manual: imprime tempos"]
async fn loopback() {
    bindnet_p2p::home::start();
    for (udp, names) in [(false, ["programa-tcp", "programa-tcp-rato"]), (true, ["programa-udp", "programa-udp-rato"])] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut other = Command::new(std::env::current_exe().unwrap())
            .args(["udp::bench::turns::loopback::peer", "--exact", "--ignored", "--nocapture"])
            .env("BENCH_PEER", listener.local_addr().unwrap().to_string())
            .env("BENCH_UDP", if udp { "1" } else { "0" })
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let (inbox, ears) = end(true);
        let (links, inbox, _) = side(listener.accept().await.unwrap().0, false, udp, udp, inbox);
        inbox.on(&links);
        until(|| links.of(Session::Control).is_some_and(|link| link.udp == udp)).await;
        sleep(Duration::from_millis(500)).await;
        measure(links, ears, &[(names[0], Duration::ZERO), (names[1], MOUSE)], LASTS).await;
        let _ = other.kill();
        let _ = other.wait();
    }
}
