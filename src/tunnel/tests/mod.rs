use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{sleep, timeout};

use super::Tunnel;
use crate::link::road::{Receive, Road, build};

mod limits;
mod named;

pub(super) const MB: usize = 1 << 20;

/// Um serviço que devolve o que recebe.
pub(super) async fn echo() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut from, mut to) = stream.into_split();
                let _ = tokio::io::copy(&mut from, &mut to).await;
                let _ = to.shutdown().await;
            });
        }
    });
    address
}

async fn pair() -> (Arc<Tunnel>, Arc<Tunnel>) {
    let target = echo().await;
    let (phone, computer) = (Tunnel::new(false, target), Tunnel::new(true, target));
    tokio::spawn(phone.clone().pump());
    tokio::spawn(computer.clone().pump());
    (phone, computer)
}

fn listen(tunnel: &Arc<Tunnel>) -> Receive {
    let tunnel = tunnel.clone();
    Box::new(move |link, kind, data| tunnel.receive(link, kind, data))
}

pub(super) async fn road(name: &str, rate: usize, delay: u64, a: &Arc<Tunnel>, b: &Arc<Tunnel>) -> Road {
    build(name, rate as f64, delay, &a.links, &b.links, listen(a), listen(b)).await
}

fn payload(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 31 + i / 977) as u8).collect()
}

/// Envia tudo e confere que volta igual, por ordem e até ao fim.
async fn round_trip(tunnel: &Arc<Tunnel>, data: Vec<u8>) {
    let (id, mut arriving) = tunnel.open();
    let (sender, all) = (tunnel.clone(), data.clone());
    tokio::spawn(async move {
        for part in all.chunks(16 << 10) {
            assert!(sender.write(id, part.to_vec()).await);
        }
        sender.finish(id);
    });
    let back = timeout(Duration::from_secs(20), collect(tunnel, id, &mut arriving)).await.expect("a ligação parou");
    assert!(back == data, "voltaram {} de {} bytes", back.len(), data.len());
}

async fn collect(tunnel: &Tunnel, id: u32, arriving: &mut UnboundedReceiver<Vec<u8>>) -> Vec<u8> {
    let mut back = vec![];
    while let Some(part) = arriving.recv().await {
        tunnel.consumed(id, part.len());
        back.extend(part);
    }
    back
}

#[tokio::test]
async fn many_connections_share_every_link() {
    let (phone, computer) = pair().await;
    let cable = road("cabo", 40 * MB, 1, &phone, &computer).await;
    let air = road("rede", 40 * MB, 2, &phone, &computer).await;
    let work = (1..6).map(|size| round_trip(&phone, payload(size * MB / 2)));
    futures_join(work.collect()).await;
    let (by_cable, by_air) = (cable.passed.load(Relaxed), air.passed.load(Relaxed));
    assert!(by_cable > MB as u64 && by_air > MB as u64, "cabo {by_cable}, rede {by_air}");
    let closed = || [&phone, &computer].iter().all(|side| side.state.lock().unwrap().flows.is_empty());
    for _ in (0..500).take_while(|_| !closed()) {
        sleep(Duration::from_millis(10)).await; // as últimas confirmações ainda vão a caminho
    }
    assert!(closed());
}

async fn futures_join(work: Vec<impl Future<Output = ()>>) {
    let mut work: Vec<_> = work.into_iter().map(Box::pin).collect();
    std::future::poll_fn(|cx| {
        work.retain_mut(|one| one.as_mut().poll(cx).is_pending());
        if work.is_empty() { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    })
    .await;
}

#[tokio::test]
async fn a_closed_link_does_not_break_the_connection() {
    let (phone, computer) = pair().await;
    let cable = road("cabo", 10 * MB, 1, &phone, &computer).await;
    let _air = road("rede", 10 * MB, 3, &phone, &computer).await;
    let cut = async {
        sleep(Duration::from_millis(150)).await;
        cable.near.close();
    };
    tokio::join!(round_trip(&phone, payload(4 * MB)), cut);
}

#[tokio::test]
async fn a_silent_link_does_not_break_the_connection() {
    let (phone, computer) = pair().await;
    let cable = road("cabo", 10 * MB, 1, &phone, &computer).await;
    let _air = road("rede", 10 * MB, 3, &phone, &computer).await;
    let cut = async {
        sleep(Duration::from_millis(150)).await;
        cable.frozen.store(true, Relaxed);
    };
    tokio::join!(round_trip(&phone, payload(4 * MB)), cut);
}

#[tokio::test]
async fn it_survives_a_moment_without_any_link() {
    let (phone, computer) = pair().await;
    let cable = road("cabo", 10 * MB, 1, &phone, &computer).await;
    let swap = async {
        sleep(Duration::from_millis(100)).await;
        cable.near.close();
        sleep(Duration::from_millis(700)).await;
        road("rede", 10 * MB, 3, &phone, &computer).await
    };
    tokio::join!(round_trip(&phone, payload(3 * MB)), swap);
}

#[tokio::test]
async fn a_service_that_is_down_ends_the_connection() {
    let (phone, _) = pair().await;
    let nobody = Tunnel::new(true, "127.0.0.1:1".parse::<SocketAddr>().unwrap());
    tokio::spawn(nobody.clone().pump());
    let _cable = road("cabo", 10 * MB, 1, &phone, &nobody).await;
    let (id, mut arriving) = phone.open();
    assert!(phone.write(id, vec![1]).await);
    assert!(timeout(Duration::from_secs(3), arriving.recv()).await.unwrap().is_none());
    assert!(!phone.write(id, vec![1]).await);
}
