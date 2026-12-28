use std::time::Duration;

use tokio::time::{Instant, sleep};

use super::*;
use crate::link::Medium;

/// Uma captura que demora a abrir e depois dá uma imagem de 20 em 20 ms, marcada com o débito.
async fn fake(rate: u32, output: Output) {
    sleep(Duration::from_millis(1500)).await;
    for n in 0.. {
        let media = Media::Video { key: n == 0, micros: n * 20_000, data: Arc::new(rate.to_be_bytes().to_vec()) };
        if output.send(media).is_err() {
            return;
        }
        sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_picture_goes_on_until_the_next_quality_is_ready() {
    let (links, link) = (Set::new(true), Link::new(Medium { kind: "network", name: "a".into() }, "a".into(), "a".into(), true));
    links.add(link.clone());
    let capture = |rate, output, _: Arc<Pace>| fake(rate, output);
    let mut now = Showing::open(&links, Session::Control, 5000, Arc::default(), &capture);
    assert!(now.opened().await);
    let (work, seen) = (Some(link.clone()), Instant::now());
    let changing = async {
        let mut next = now.replaced(&links, Session::Control, &work, 2500, &capture).await.ok().expect("não mudou");
        next.send(&links, &work).await;
    };
    let (mut rates, mut last, mut worst) = (vec![], seen, Duration::ZERO);
    let watching = async {
        while seen.elapsed() < Duration::from_secs(4) {
            let (kind, data) = link.queue.next().await;
            if kind == VIDEO {
                (worst, last) = (worst.max(last.elapsed()), Instant::now());
                rates.push(data[data.len() - 4..].to_vec());
            }
        }
    };
    tokio::select! { _ = changing => unreachable!("a captura não acaba"), _ = watching => {} }
    assert!(worst <= Duration::from_millis(40), "a imagem parou {worst:?}");
    rates.dedup();
    assert_eq!(rates, [5000u32.to_be_bytes(), 2500u32.to_be_bytes()]);
}

/// Um canal que ainda anda leva a imagem até haver outra completa para o novo.
#[tokio::test(start_paused = true)]
async fn moving_to_another_link_does_not_stop_the_picture() {
    let link = |name: &str| Link::new(Medium { kind: "network", name: name.into() }, name.into(), name.into(), true);
    let (links, old, new) = (Set::new(true), link("a"), link("b"));
    links.add(old.clone());
    let start = Instant::now();
    let showing = crate::screen::stream::show(&links, Session::Control, |rate, output, _| fake(rate, output));
    let mut seen: Vec<(Duration, bool, u64, bool)> = vec![];
    let watching = async {
        let mut moved = false;
        while start.elapsed() < Duration::from_secs(6) {
            let (fresh, (kind, data)) = tokio::select! { frame = old.queue.next() => (false, frame), frame = new.queue.next() => (true, frame) };
            if kind == VIDEO {
                seen.push((start.elapsed(), fresh, u64::from_be_bytes(data[1..9].try_into().unwrap()), data[0] == 1));
            }
            if !moved && start.elapsed() > Duration::from_secs(3) {
                moved = true;
                // O controle passa já para o novo, que responde; o antigo calou-se mas não caiu.
                links.add(new.clone());
                old.ask();
                tokio::time::advance(Duration::from_millis(600)).await;
                new.touch();
            }
        }
    };
    tokio::select! { _ = showing => unreachable!("a captura não acaba"), _ = watching => {} }
    let first = seen.iter().position(|(_, fresh, ..)| *fresh).expect("não passou para o canal novo");
    assert!(seen[first].3, "o canal novo começa por uma imagem completa");
    assert!(seen[first..].iter().all(|(_, fresh, ..)| *fresh), "não volta ao antigo");
    assert!(seen.windows(2).all(|pair| pair[1].2 > pair[0].2), "os instantes nunca recuam");
    let worst = seen.windows(2).map(|pair| pair[1].0 - pair[0].0).max().unwrap();
    // Os 600 ms são os do relógio adiantado no ensaio.
    assert!(worst <= Duration::from_millis(640), "a imagem parou {worst:?}");
}
