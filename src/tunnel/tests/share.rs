//! Várias ligações repartidas por todos os canais.
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use tokio::time::sleep;

use super::{MB, pair, payload, road, round_trip};

#[tokio::test]
async fn many_connections_share_every_link() {
    let (phone, computer) = pair().await;
    let cable = road("cabo", 40 * MB, 1, &phone, &computer).await;
    let air = road("rede", 40 * MB, 2, &phone, &computer).await;
    let work = (1..6).map(|size| round_trip(&phone, payload(size * MB / 2)));
    futures_join(work.collect()).await;
    let (by_cable, by_air) = (cable.passed.load(Relaxed), air.passed.load(Relaxed));
    // A repartição depende do relógio real, e com os outros ensaios a disputar o processador chegou a ser
    // de 15 MB para um lado e 0,8 MB para o outro: exige-se que os dois trabalhem, não que se equilibrem.
    let least = MB as u64 / 4;
    assert!(by_cable > least && by_air > least, "cabo {by_cable}, rede {by_air}");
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
