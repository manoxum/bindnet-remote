use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::link::{Link, Medium, Session, Set};
use crate::wire::frames::{MOTION, PING, PONG};

fn link(name: &str, remote: &str, path: &str) -> Arc<Link> {
    Link::new(Medium { kind: "network", name: name.into() }, path.into(), remote.into(), true)
}

/// Responde a tudo; `delay(n)` diz quanto demora a resposta número `n`, e se foi pedida depois de uma pausa.
fn answer(link: &Arc<Link>, delay: impl Fn(u32, bool) -> u64 + Send + 'static) {
    let asking = link.clone();
    tokio::spawn(async move { asking.ping().await });
    let link = link.clone();
    tokio::spawn(async move {
        let (mut count, mut last) = (0, tokio::time::Instant::now());
        loop {
            let (kind, data) = link.queue.next().await;
            if kind != PING {
                continue;
            }
            let (idle, link) = (last.elapsed() > Duration::from_millis(100), link.clone());
            (count, last) = (count + 1, tokio::time::Instant::now());
            let micros = delay(count, idle);
            tokio::spawn(async move {
                sleep(Duration::from_micros(micros)).await;
                link.arrived(PONG, data, &mut |_, _| {});
            });
        }
    });
}

/// Usa o controle `seconds` segundos e conta as trocas.
async fn drive(set: &Arc<Set>, seconds: u64) -> (u32, Arc<Link>) {
    let (mut now, mut moves) = (set.of(Session::Control).unwrap(), 0);
    for tick in 0..seconds * 20 {
        set.send(MOTION, vec![0; 8]);
        if tick % 20 == 0 {
            set.tend();
        }
        let next = set.of(Session::Control).unwrap();
        moves += u32::from(!Arc::ptr_eq(&now, &next));
        now = next;
        sleep(Duration::from_millis(50)).await;
    }
    (moves, now)
}

/// Um rádio que se cala de vez em quando, medido em dois endereços do mesmo computador.
#[tokio::test(start_paused = true)]
async fn two_addresses_over_the_same_radio_never_take_turns() {
    let set = Set::new(true);
    for (path, step) in [("a", 7), ("b", 11)] {
        let link = link("radio", "telefone", path);
        assert!(set.add(link.clone()));
        answer(&link, move |n, _| if (n / 40 + step) % 3 == 0 { 30_000 } else { 1_600 });
    }
    sleep(Duration::from_secs(3)).await;
    assert_eq!(drive(&set, 300).await.0, 0);
}

/// Parado, o hotspot mede 75 ms por o telefone dormir; a trabalhar, 2 ms. Tem de ganhar a um de 12 ms.
#[tokio::test(start_paused = true)]
async fn a_sleeping_radio_is_tried_awake_before_it_is_judged() {
    let set = Set::new(true);
    let (slow, radio) = (link("rede", "x", "a"), link("radio", "y", "b"));
    assert!(set.add(slow.clone()) && set.add(radio.clone()));
    answer(&slow, |_, _| 12_000);
    answer(&radio, |_, idle| if idle { 75_000 } else { 2_000 });
    sleep(Duration::from_secs(5)).await;
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &slow), "parados, parece melhor");
    let (moves, now) = drive(&set, 60).await;
    assert!(moves == 1 && Arc::ptr_eq(&now, &radio), "{moves} trocas");
}

/// Dois caminhos diferentes, igualmente irregulares: não há ganho, não se troca.
#[tokio::test(start_paused = true)]
async fn equal_links_do_not_swing() {
    let set = Set::new(true);
    for (name, seed) in [("a", 1u32), ("b", 5)] {
        let link = link(name, name, name);
        assert!(set.add(link.clone()));
        answer(&link, move |n, _| if (n * 7 + seed) % 13 < 2 { 22_000 } else { 1_600 });
    }
    sleep(Duration::from_secs(3)).await;
    assert_eq!(drive(&set, 600).await.0, 0);
}
